//! Turns a picture of a slip into printer commands.

use std::{cell::RefCell, rc::Rc};

use escpos::{
    driver::Driver,
    errors::Result,
    printer::Printer,
    utils::{Protocol, RealTimeStatusRequest, RealTimeStatusResponse},
};
use print_protocol::{agent::PrinterState, draw::Paper};

/// Collects what would go to the printer.
#[derive(Clone, Default)]
struct Collector(Rc<RefCell<Vec<u8>>>);

impl Driver for Collector {
    fn name(&self) -> String {
        "collector".into()
    }

    fn write(&self, data: &[u8]) -> Result<()> {
        self.0.borrow_mut().extend_from_slice(data);
        Ok(())
    }

    fn read(&self, _: &mut [u8]) -> Result<usize> {
        Ok(0)
    }

    fn flush(&self) -> Result<()> {
        Ok(())
    }
}

/// Cheap printers have little memory. A strip of this many rows fits them all.
const STRIP: u32 = 128;
const GS: u8 = 0x1d;

/// Everything for one slip: start, picture, feed past the blade, cut.
pub fn slip_commands(paper: &Paper) -> Vec<u8> {
    let collector = Collector::default();
    let mut printer = Printer::new(collector.clone(), Protocol::default(), None);
    let made = (|| -> Result<()> {
        printer.init()?;
        let width = u16::try_from(paper.row_bytes()).unwrap_or(u16::MAX).to_le_bytes();
        for from in (0..paper.height).step_by(STRIP as usize) {
            let rows = STRIP.min(paper.height - from);
            let height = u16::try_from(rows).unwrap_or(0).to_le_bytes();
            // "GS v 0": a raster picture, which every ESC/POS printer knows.
            let mut strip = vec![GS, b'v', b'0', 0, width[0], width[1], height[0], height[1]];
            strip.extend_from_slice(paper.rows(from, rows));
            printer.custom(&strip)?;
        }
        printer.feeds(4)?.partial_cut()?.print()?;
        Ok(())
    })();
    // Collecting bytes in memory can't fail.
    debug_assert!(made.is_ok());
    drop(printer);
    collector.0.take()
}

/// "Are you done?" A printer answers this only after everything before it.
pub(crate) const DONE_YET: [u8; 3] = [GS, b'r', 1];

/// Questions a printer answers at once, even while it prints or is out of
/// paper. In this order, the worst news first.
pub(crate) const QUESTIONS: [RealTimeStatusRequest; 4] = [
    RealTimeStatusRequest::Printer,
    RealTimeStatusRequest::OfflineCause,
    RealTimeStatusRequest::RollPaperSensor,
    RealTimeStatusRequest::ErrorCause,
];

pub(crate) fn question(ask: RealTimeStatusRequest) -> [u8; 3] {
    let (number, _): (u8, u8) = ask.into();
    [0x10, 0x04, number]
}

/// `None` if the answer makes no sense, as with printers that send other
/// things back.
pub(crate) fn understand(answers: &[u8; 4]) -> Option<PrinterState> {
    use RealTimeStatusResponse as R;
    let mut said = std::collections::HashMap::new();
    for (ask, answer) in QUESTIONS.into_iter().zip(answers) {
        said.extend(R::parse(ask, *answer).ok()?);
    }
    let is = |what: R| said.get(&what).copied().unwrap_or(false);
    Some(if !is(R::CoverClosed) {
        PrinterState::CoverOpen
    } else if is(R::PrintingStopsDueToPaperEnd) || !is(R::RollPaperEndSensorPaperPresent) {
        PrinterState::PaperOut
    } else if is(R::AutocutterErrorOccurred)
        || is(R::UnrecoverableErrorOccurred)
        || is(R::ErrorOccurred)
        || !is(R::Online)
    {
        PrinterState::Trouble
    } else {
        PrinterState::Ready
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use print_protocol::{FORMAT, Kind, Language, Marks, Ticket, draw};

    #[test]
    fn a_slip_is_a_picture_in_strips_and_a_cut() {
        let ticket = Ticket {
            format: FORMAT,
            kind: Kind::Test,
            language: Language::En,
            station: String::new(),
            table: String::new(),
            is_takeaway: false,
            order_number: 0,
            ordered_at: "1 Jan 12:30".into(),
            is_rush: false,
            lines: vec![],
            note: String::new(),
            reason: String::new(),
        };
        let paper = draw::draw(&ticket, Marks::default(), draw::WIDE);
        let data = slip_commands(&paper);
        assert_eq!(data[..2], [0x1b, b'@']);
        let strips = paper.height.div_ceil(STRIP) as usize;
        let picture = paper.rows(0, paper.height).len();
        assert!(data.len() > picture + strips * 8 && data.len() < picture + strips * 8 + 20);
        assert_eq!(data[2..8], [GS, b'v', b'0', 0, 72, 0]);
        // "GS V 65": feed past the blade, and cut all but a corner.
        assert_eq!(data[data.len() - 4..data.len() - 1], [GS, b'V', 65]);
    }

    #[test]
    fn status_answers_become_plain_states() {
        const FINE: u8 = 0b0001_0010;
        assert_eq!(understand(&[FINE; 4]), Some(PrinterState::Ready));
        assert_eq!(understand(&[FINE, FINE | 0b100, FINE, FINE]), Some(PrinterState::CoverOpen));
        assert_eq!(
            understand(&[FINE | 0b1000, FINE | 0b10_0000, FINE | 0b110_0000, FINE]),
            Some(PrinterState::PaperOut)
        );
        assert_eq!(understand(&[FINE, FINE, FINE, FINE | 0b1000]), Some(PrinterState::Trouble));
        assert_eq!(understand(&[0xff; 4]), None);
        assert_eq!(understand(&[0; 4]), None);
    }
}
