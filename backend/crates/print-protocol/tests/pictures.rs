//! Every kind of ticket, at both paper widths and in three languages, compared
//! dot by dot with an accepted picture. To accept a change on purpose:
//! `ACCEPT_PICTURES=1 cargo test -p print-protocol --features draw`.
#![cfg(feature = "draw")]

use std::{fs, path::Path};

use print_protocol::{
    FORMAT, Kind, Language, Line, Mark, Marks, Ticket,
    draw::{NARROW, WIDE, draw},
};

fn ticket(language: Language, kind: Kind) -> Ticket {
    let (rice, tea, size, note, whole, reason) = match language {
        Language::En => (
            "Nasi Lemak Ayam Rendang",
            "Teh Tarik",
            "Large",
            "no peanuts, allergy",
            "Birthday table",
            "Guest left",
        ),
        Language::Ms => (
            "Nasi Lemak Ayam Rendang",
            "Teh Tarik",
            "Besar",
            "tanpa kacang, alahan",
            "Meja hari jadi",
            "Tetamu sudah pulang",
        ),
        Language::Zh => ("仁当鸡椰浆饭", "拉茶", "大杯", "不要花生，过敏", "生日桌", "客人离开了"),
    };
    let mark = |mark| {
        if kind == Kind::Change { mark } else { Mark::None }
    };
    let struck = if kind == Kind::Void { Mark::Struck } else { mark(Mark::Struck) };
    Ticket {
        format: FORMAT,
        kind,
        language,
        station: if kind == Kind::Change { "Bar".into() } else { String::new() },
        table: "5".into(),
        is_takeaway: false,
        order_number: 1042,
        ordered_at: "30 Dec 12:30".into(),
        is_rush: kind == Kind::Order,
        lines: vec![
            Line {
                quantity: 2,
                was: if kind == Kind::Change { 1 } else { 0 },
                name: rice.into(),
                details: vec![size.into(), "Telur mata 煎蛋".into()],
                note: note.into(),
                mark: if kind == Kind::Void { Mark::Struck } else { mark(Mark::Changed) },
            },
            Line { quantity: 1, name: tea.into(), mark: struck, ..Line::default() },
            Line {
                quantity: 1,
                name: "Kopi O".into(),
                mark: if kind == Kind::Void { Mark::Struck } else { mark(Mark::Added) },
                ..Line::default()
            },
        ],
        note: if kind == Kind::Order { whole.into() } else { String::new() },
        reason: if kind == Kind::Void { reason.into() } else { String::new() },
    }
}

fn compare(name: &str, drawn: &[u8]) -> Result<(), String> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pictures");
    let file = folder.join(format!("{name}.png"));
    if std::env::var_os("ACCEPT_PICTURES").is_some() {
        fs::create_dir_all(&folder).unwrap();
        fs::write(&file, drawn).unwrap();
        return Ok(());
    }
    let accepted = fs::read(&file).map_err(|_| format!("{name}: no accepted picture"))?;
    if accepted == drawn {
        return Ok(());
    }
    let new = std::env::temp_dir().join(format!("{name}.png"));
    fs::write(&new, drawn).unwrap();
    Err(format!("{name}: looks different, see {}", new.display()))
}

#[test]
fn every_ticket_looks_as_accepted() {
    let kinds = [
        ("order", Kind::Order, Marks::default()),
        ("change", Kind::Change, Marks { is_backup: true, ..Marks::default() }),
        ("void", Kind::Void, Marks { is_duplicate: true, ..Marks::default() }),
        ("test", Kind::Test, Marks { is_copy: true, ..Marks::default() }),
    ];
    let mut wrong = vec![];
    for (language, code) in [(Language::En, "en"), (Language::Ms, "ms"), (Language::Zh, "zh")] {
        for (width, mm) in [(WIDE, 80), (NARROW, 58)] {
            for (name, kind, marks) in kinds {
                let paper = draw(&ticket(language, kind), marks, width);
                assert_eq!(paper.width, width);
                let name = format!("{name}-{code}-{mm}mm");
                wrong.extend(compare(&name, &paper.to_png()).err());
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// People write anything in a note. It must neither break the program nor
/// print a mile of paper.
#[test]
fn strange_text_is_drawn_too() {
    let mut odd = ticket(Language::En, Kind::Order);
    odd.lines[0].name = "Supercalifragilisticexpialidociousnasilemak".repeat(3);
    odd.lines[0].note = "🔥 pedas\n\n\n\n\u{200f}\u{0}  sangat   ا".into();
    odd.note = "很".repeat(200);
    odd.table = String::new();
    for width in [WIDE, NARROW] {
        let paper = draw(&odd, Marks::default(), width);
        assert!(paper.height < 2_500, "{} dots", paper.height);
        let right_edge = (0..paper.height).filter(|y| paper.is_black(width - 1, *y)).count();
        // Only the banner and the rules reach the edge; letters don't.
        assert!(right_edge < 120, "{right_edge}");
    }
}

#[test]
fn a_ticket_is_ready_quickly_and_is_small() {
    let order = ticket(Language::Zh, Kind::Order);
    draw(&order, Marks::default(), WIDE);
    let start = std::time::Instant::now();
    let paper = draw(&order, Marks::default(), WIDE);
    assert!(start.elapsed().as_millis() < 1_000, "{:?}", start.elapsed());
    assert!(paper.rows(0, paper.height).len() < 80_000);
    assert_eq!(paper.rows(paper.height, 10).len(), 0);
    assert_eq!(paper.rows(0, 2).len(), 144);
}
