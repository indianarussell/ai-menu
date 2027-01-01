//! What the built-in waiter says, in the diner's language. A native speaker
//! has to check the Malay and Chinese before launch.

use crate::{Dish, HalalStatus, Language, Mood};

/// The dish as the diner reads it on the menu.
pub(super) fn name(dish: &Dish, language: Language) -> &str {
    dish.details.name_in.or(language, &dish.details.name)
}

pub(super) fn in_language(
    language: Language,
    en: impl Into<String>,
    ms: impl Into<String>,
    zh: impl Into<String>,
) -> String {
    match language {
        Language::En => en.into(),
        Language::Ms => ms.into(),
        Language::Zh => zh.into(),
    }
}

pub(super) fn added(list: &str, table: &str, language: Language) -> String {
    in_language(
        language,
        format!("Added {list} to your Table {table} basket."),
        format!("{list} ditambah ke bakul Meja {table} anda."),
        format!("已将 {list} 加入 {table} 号桌的购物篮。"),
    )
}

pub(super) fn removed(list: &str, language: Language) -> String {
    in_language(
        language,
        format!("Removed {list} from your basket."),
        format!("{list} dikeluarkan daripada bakul anda."),
        format!("已从购物篮移除 {list}。"),
    )
}

pub(super) fn choose_first(list: &str, language: Language) -> String {
    in_language(
        language,
        format!("{list}: please tap it below and choose how you'd like it."),
        format!("{list}: sila ketik di bawah dan pilih cara yang anda suka."),
        format!("{list}：请点击下方并选择您想要的做法。"),
    )
}

pub(super) fn a_few(language: Language) -> String {
    in_language(
        language,
        "Here are a few you might like.",
        "Ini beberapa hidangan yang mungkin anda suka.",
        "这几道您可能会喜欢。",
    )
}

pub(super) fn tell_me(language: Language) -> String {
    in_language(
        language,
        "Tell me what you're craving, your spice level or your budget, and I'll help you choose. For halal or allergy questions, please ask our staff.",
        "Beritahu saya apa yang anda teringin, tahap pedas atau bajet anda, dan saya bantu pilih. Untuk soalan halal atau alahan, sila tanya staf kami.",
        "告诉我您想吃什么、能吃多辣或预算多少，我来帮您选。清真或过敏问题请询问店员。",
    )
}

pub(super) fn popular(language: Language) -> String {
    in_language(
        language,
        "These are the dishes regulars order most. Tap + Add below, or ask me to add them.",
        "Inilah hidangan yang paling kerap dipesan pelanggan tetap. Ketik + Tambah di bawah, atau minta saya tambahkan.",
        "这些是熟客最常点的。点击下方“+ 添加”，或让我帮您加入。",
    )
}

pub(super) fn specials(language: Language) -> String {
    in_language(
        language,
        "Fresh from today's specials board. Tap + Add below to put one in your basket.",
        "Terus daripada papan istimewa hari ini. Ketik + Tambah di bawah untuk masukkan ke bakul.",
        "今日特选新鲜推出。点击下方“+ 添加”即可加入购物篮。",
    )
}

pub(super) fn vegetarian(language: Language) -> String {
    in_language(
        language,
        "Here are our vegetarian dishes. Tap + Add below to order.",
        "Ini hidangan vegetarian kami. Ketik + Tambah di bawah untuk memesan.",
        "这些是我们的素食。点击下方“+ 添加”即可点餐。",
    )
}

pub(super) fn spicy(language: Language) -> String {
    in_language(
        language,
        "Craving some heat? These are our spicy favourites.",
        "Teringin yang pedas? Ini kegemaran pedas kami.",
        "想吃辣？这些是我们的招牌辣味。",
    )
}

pub(super) fn for_weather(condition: &str, mood: Mood, temp_c: i32, language: Language) -> String {
    let (ms, zh) = match mood {
        Mood::Hot => ("cuaca panas", "炎热"),
        Mood::Rainy => ("cuaca hujan", "下雨"),
        Mood::Evening => ("suasana petang", "傍晚"),
    };
    in_language(
        language,
        format!(
            "For {condition} ({temp_c}°C), these hit the spot. Tap + Add below, or ask me to add them."
        ),
        format!(
            "Untuk {ms} ({temp_c}°C), ini memang sesuai. Ketik + Tambah di bawah, atau minta saya tambahkan."
        ),
        format!("{zh}的天气（{temp_c}°C）最适合这几道。点击下方“+ 添加”，或让我帮您加入。"),
    )
}

pub(super) fn help(table: &str, language: Language) -> String {
    in_language(
        language,
        format!(
            "I can help Table {table} with weather picks, specials or quick ordering. Try \"I want something spicy and a cold drink\"."
        ),
        format!(
            "Saya boleh bantu Meja {table} dengan cadangan ikut cuaca, hidangan istimewa atau pesanan pantas. Cuba \"nak sesuatu yang pedas dan minuman sejuk\"."
        ),
        format!("我可以为 {table} 号桌推荐应景菜品、今日特选或帮您快速点餐。"),
    )
}

pub(super) fn allergy_before_sending(language: Language) -> String {
    in_language(
        language,
        " Please tell our staff about any allergy before you send it.",
        " Sila beritahu staf kami tentang sebarang alahan sebelum menghantarnya.",
        "发送前，请把您的过敏情况告诉店员。",
    )
}

pub(super) fn ask_about_allergy(language: Language) -> String {
    in_language(
        language,
        "Please tell our staff about any allergy before you order. I can't promise that a dish is safe.",
        "Sila beritahu staf kami tentang sebarang alahan sebelum memesan. Saya tidak boleh menjamin sesuatu hidangan itu selamat.",
        "点餐前请把您的过敏情况告诉店员。我无法保证任何菜品是安全的。",
    )
}

pub(super) fn allergens(dish: &Dish, language: Language) -> String {
    let name = name(dish, language);
    let has_more = !dish.groups.is_empty() || !dish.details.combo.is_empty();
    let mut text = match &dish.details.allergens {
        None => in_language(
            language,
            format!("Allergens for {name} aren't recorded."),
            format!("Alergen untuk {name} tidak direkodkan."),
            format!("{name}的过敏原没有记录。"),
        ),
        Some(list) if list.is_empty() => in_language(
            language,
            format!("No allergens are listed for {name}, but the list may not be complete."),
            format!(
                "Tiada alergen disenaraikan untuk {name}, tetapi senarai mungkin tidak lengkap."
            ),
            format!("{name}没有列出过敏原，但清单可能不完整。"),
        ),
        Some(list) => {
            let list = list.join(", ");
            in_language(
                language,
                format!("Allergens recorded for {name}: {list}."),
                format!("Alergen direkodkan untuk {name}: {list}."),
                format!("{name}记录的过敏原：{list}。"),
            )
        }
    };
    if has_more {
        text.push_str(&in_language(
            language,
            " That doesn't cover its extras or set dishes.",
            " Itu tidak termasuk tambahan atau hidangan setnya.",
            "不包括加料或套餐内的其他菜品。",
        ));
    }
    text
}

pub(super) fn halal(dish: &Dish, language: Language) -> String {
    let name = name(dish, language);
    match dish.details.halal {
        HalalStatus::Certified => in_language(
            language,
            format!("{name} is recorded as halal certified."),
            format!("{name} direkodkan sebagai disahkan halal."),
            format!("{name}记录为清真认证。"),
        ),
        HalalStatus::MuslimFriendly => in_language(
            language,
            format!(
                "{name} is recorded as Muslim-friendly, but not as halal certified. Please ask our staff if you'd like to know more."
            ),
            format!(
                "{name} direkodkan sebagai mesra Muslim, tetapi bukan disahkan halal. Sila tanya staf kami untuk maklumat lanjut."
            ),
            format!("{name}记录为穆斯林友好，但没有清真认证。如需了解更多，请询问店员。"),
        ),
        HalalStatus::NonHalal => in_language(
            language,
            format!("{name} is recorded as not halal."),
            format!("{name} direkodkan sebagai tidak halal."),
            format!("{name}记录为非清真。"),
        ),
        HalalStatus::Unspecified => in_language(
            language,
            format!(
                "The halal status of {name} isn't recorded, so I can't tell you. Please ask our staff."
            ),
            format!(
                "Status halal {name} tidak direkodkan, jadi saya tidak dapat memberitahu. Sila tanya staf kami."
            ),
            format!("{name}没有记录是否清真，所以我无法回答。请询问店员。"),
        ),
    }
}

pub(super) fn halal_in_general(count: usize, language: Language) -> String {
    if count == 0 {
        return in_language(
            language,
            "Halal status isn't recorded for our dishes, so I can't tell you. Please ask our staff.",
            "Status halal hidangan kami tidak direkodkan, jadi saya tidak dapat memberitahu. Sila tanya staf kami.",
            "我们的菜品没有记录是否清真，所以我无法回答。请询问店员。",
        );
    }
    in_language(
        language,
        format!(
            "{count} of our dishes have a recorded halal or Muslim-friendly status. Tap Halal/No Pork on the menu to see them, and please ask our staff about any other dish."
        ),
        format!(
            "{count} hidangan kami mempunyai status halal atau mesra Muslim yang direkodkan. Ketik Halal/Tiada Babi pada menu untuk melihatnya, dan sila tanya staf kami tentang hidangan lain."
        ),
        format!(
            "我们有 {count} 道菜记录为清真或穆斯林友好。点击菜单上的“清真/不含猪肉”查看，其他菜品请询问店员。"
        ),
    )
}
