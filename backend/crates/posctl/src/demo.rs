//! What a sample menu needs beyond the old system's dishes: a bar, a paid
//! extra, a size, a set and names in three languages.

use std::error::Error;

use application::UnitOfWork;
use domain::{
    Choice, ChoiceId, ComboSlot, Dish, DishDraft, DishId, GroupId, MoneySen, OptionGroup, OutletId,
    Station, StationId, Translated,
};
use infra::Database;

const NAMES: [(&str, &str, &str); 15] = [
    ("Nasi Lemak Ayam Berempah", "Nasi Lemak Ayam Berempah", "香料炸鸡椰浆饭"),
    ("Heritage Sarawak Laksa", "Laksa Sarawak Warisan", "传统砂拉越叻沙"),
    ("Smoked Duck Aglio Olio", "Aglio Olio Itik Salai", "烟熏鸭蒜香意面"),
    ("Salted Egg Buttermilk Chicken", "Ayam Buttermilk Telur Masin", "咸蛋奶油鸡"),
    ("Wild Mushroom Truffle Risotto", "Risotto Trufel Cendawan Liar", "野菌松露炖饭"),
    ("Roasted Chicken & Pesto Melt", "Sandwic Ayam Panggang & Pesto", "烤鸡青酱芝士三明治"),
    ("Truffle Parmesan Fries", "Kentang Goreng Trufel Parmesan", "松露帕玛森薯条"),
    ("Crispy Sambal Cauliflower", "Kubis Bunga Sambal Rangup", "香脆叁巴花椰菜"),
    ("Spiced Pumpkin & Coconut Soup", "Sup Labu & Santan Berempah", "香料南瓜椰奶汤"),
    ("Iced Teh Tarik Gula Apong", "Teh Tarik Ais Gula Apong", "冰亚答糖拉茶"),
    ("Iced Yuzu Espresso Tonic", "Tonik Espresso Yuzu Ais", "冰柚子浓缩汤力"),
    ("Hot Ginger Lemongrass Tea", "Teh Halia Serai Panas", "热姜香茅茶"),
    ("Gula Melaka Pandan Latte", "Latte Pandan Gula Melaka", "椰糖班兰拿铁"),
    ("Basque Burnt Cheesecake", "Kek Keju Hangus Basque", "巴斯克焦香芝士蛋糕"),
    ("Warm Pandan Kaya Croissant", "Croissant Kaya Pandan Hangat", "暖班兰咖椰牛角包"),
];

fn names(ms: &str, zh: &str) -> Translated {
    Translated { ms: ms.into(), zh: zh.into() }
}

fn choice((name, ms, zh): (&str, &str, &str), price: i64) -> Choice {
    Choice {
        id: ChoiceId::generate(),
        name: name.into(),
        name_in: names(ms, zh),
        price: MoneySen::new(price),
        is_available: true,
    }
}

/// Runs once, right after the sample dishes were added.
pub async fn add_depth(db: &Database, outlet: OutletId) -> Result<(), Box<dyn Error>> {
    let tx = db.begin().await?;
    let bar =
        Station { id: StationId::generate(), name: "Bar".into(), archived_at: None, version: 1 };
    tx.kitchen().insert_station(outlet, &bar).await?;
    let extras = OptionGroup {
        id: GroupId::generate(),
        name: "Extras".into(),
        name_in: names("Tambahan", "加料"),
        min: 0,
        max: 3,
        choices: vec![
            choice(("Fried egg", "Telur mata", "煎蛋"), 200),
            choice(("Extra sambal", "Sambal lebih", "加叁巴"), 100),
            choice(("Extra rice", "Nasi tambah", "加饭"), 250),
        ],
        version: 1,
    };
    let hot_or_iced = OptionGroup {
        id: GroupId::generate(),
        name: "Hot or iced".into(),
        name_in: names("Panas atau ais", "冷热"),
        min: 1,
        max: 1,
        choices: vec![choice(("Hot", "Panas", "热"), 0), choice(("Iced", "Ais", "冰"), 100)],
        version: 1,
    };
    for group in [extras.clone(), hot_or_iced.clone()] {
        tx.menu().insert_group(outlet, &group.checked()?).await?;
    }

    let categories = tx.menu().categories(outlet).await?;
    let find = |name: &str| categories.iter().find(|category| category.name == name);
    for (name, ms, zh) in [
        ("Mains", "Hidangan Utama", "主食"),
        ("Sides", "Hidangan Sampingan", "小吃"),
        ("Drinks", "Minuman", "饮料"),
        ("Desserts", "Pencuci Mulut", "甜点"),
    ] {
        if let Some(category) = find(name) {
            tx.menu().rename_category(outlet, category.id, name, &names(ms, zh)).await?;
        }
    }
    let drinks = find("Drinks").map(|category| category.id);
    let dishes = tx.menu().dishes(outlet).await?;
    for dish in &dishes {
        let mut draft = dish.details.clone();
        if let Some((_, ms, zh)) = NAMES.iter().find(|(name, ..)| *name == draft.name) {
            draft.name_in = names(ms, zh);
        }
        if Some(draft.category) == drinks {
            draft.station = Some(bar.id);
        }
        if draft.name.starts_with("Nasi Lemak") {
            draft.groups = vec![extras.id];
        }
        if draft.name.ends_with("Pandan Latte") {
            // These two were free notes in the old menu.
            draft.note_chips.retain(|chip| chip != "Served hot" && chip != "Iced");
            draft.groups = vec![hot_or_iced.id];
            draft.sizes = vec![
                choice(("Regular", "Biasa", "中杯"), 1250),
                choice(("Large", "Besar", "大杯"), 1450),
            ];
        }
        tx.menu().save_dish(&dish.with(draft)?).await?;
    }

    let ids = |wanted: &[&str]| -> Vec<DishId> {
        let named = dishes.iter().filter(|d| wanted.iter().any(|w| d.details.name.contains(w)));
        named.map(|dish| dish.id).collect()
    };
    let slot = |(name, ms, zh): (&str, &str, &str), dishes| ComboSlot {
        name: name.into(),
        name_in: names(ms, zh),
        dishes,
    };
    if let Some(mains) = find("Mains") {
        let set = DishDraft {
            name_in: names("Set Tengah Hari Hearth", "Hearth 午间套餐"),
            description: "One main and one drink, for less than ordering them apart.".into(),
            combo: vec![
                slot(("Main", "Hidangan utama", "主食"), ids(&["Nasi Lemak", "Laksa"])),
                slot(("Drink", "Minuman", "饮料"), ids(&["Teh Tarik", "Lemongrass Tea"])),
            ],
            ..DishDraft::new(mains.id, "Hearth Lunch Set", MoneySen::new(2490))
        };
        let position = i64::try_from(dishes.len())?;
        let set = Dish::create(DishId::generate(), None, position, set)?;
        tx.menu().insert_dish(outlet, &set).await?;
    }
    tx.menu().bump_version(outlet).await?;
    Ok(tx.commit().await?)
}
