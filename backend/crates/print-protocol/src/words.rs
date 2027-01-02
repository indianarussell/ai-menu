//! The few fixed words on a ticket, in the kitchen's language.

use crate::Language;

#[derive(Clone, Copy, Debug)]
pub enum Word {
    Kitchen,
    Table,
    Order,
    Rush,
    Changed,
    New,
    Edited,
    Was,
    Void,
    DontMake,
    Copy,
    Duplicate,
    Backup,
    Note,
    Reason,
    Test,
    TestBody,
    Update,
}

impl Word {
    // Malay and Chinese need a check by a native speaker before launch.
    pub const fn in_language(self, language: Language) -> &'static str {
        let (en, ms, zh) = match self {
            Self::Kitchen => ("KITCHEN", "DAPUR", "厨房"),
            Self::Table => ("TABLE", "MEJA", "桌号"),
            Self::Order => ("Order", "Pesanan", "订单"),
            Self::Rush => ("RUSH", "SEGERA", "加急"),
            Self::Changed => ("ORDER CHANGED", "PESANAN DIUBAH", "订单已更改"),
            Self::New => ("NEW", "BAHARU", "新增"),
            Self::Edited => ("CHANGED", "DIUBAH", "已更改"),
            Self::Was => ("was", "asal", "原为"),
            Self::Void => ("CANCELLED", "DIBATALKAN", "已取消"),
            Self::DontMake => ("Don't make this", "Jangan sediakan", "请勿制作"),
            Self::Copy => ("COPY", "SALINAN", "副本"),
            Self::Duplicate => ("POSSIBLE DUPLICATE", "MUNGKIN BERULANG", "可能重复"),
            Self::Backup => ("FOR:", "UNTUK:", "转交："),
            Self::Note => ("Note:", "Nota:", "备注："),
            Self::Reason => ("Reason:", "Sebab:", "原因："),
            Self::Test => ("TEST PRINT", "CETAKAN UJIAN", "测试打印"),
            Self::TestBody => (
                "If you can read this, the printer works.",
                "Jika anda boleh membaca ini, pencetak berfungsi.",
                "如果您能看清这行字，说明打印机工作正常。",
            ),
            Self::Update => (
                "This ticket needs a newer print program.",
                "Tiket ini memerlukan program cetak yang lebih baharu.",
                "此单需要更新打印程序。",
            ),
        };
        match language {
            Language::En => en,
            Language::Ms => ms,
            Language::Zh => zh,
        }
    }
}
