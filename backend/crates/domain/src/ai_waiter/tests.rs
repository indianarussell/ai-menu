use super::*;
use crate::{
    HalalStatus,
    choices::{
        Translated,
        tests::{choice, group},
    },
    menu::tests::dish,
};

struct Cafe {
    menu: Vec<Dish>,
    weather: Weather,
}

/// Dishes made up for the test. Nothing in the code may know their names.
fn cafe() -> Cafe {
    let mut nasi = dish("Nasi Kerabu Biru", 1500);
    nasi.details.tags = vec!["Spicy".into()];
    nasi.details.is_best_seller = true;
    let mut stew = dish("Oxtail Stew", 2800);
    stew.details.moods = vec![Mood::Rainy];
    stew.details.aliases = vec!["stew".into()];
    let mut iced = dish("Iced Lychee Tea", 900);
    iced.details.icon = "iced-tea".into();
    iced.details.moods = vec![Mood::Hot];
    iced.details.is_best_seller = true;
    let mut cake = dish("Smoked Honey Cake", 1200);
    cake.details.is_available = false;
    let weather = Weather {
        condition: "Rainy & Cool".into(),
        mood: Mood::Rainy,
        temp_c: 24,
        humidity: 90,
        location_label: "Kuching".into(),
        is_live: true,
    };
    Cafe { menu: vec![nasi, stew, iced, cake], weather }
}

impl Cafe {
    fn context<'a>(&'a self, basket: &'a [BasketItem], recent: &'a [DishId]) -> Context<'a> {
        Context {
            language: Language::En,
            outlet_name: "Test Cafe",
            table_label: "4",
            local_time: "19:30",
            weather: &self.weather,
            menu: &self.menu,
            basket,
            recent,
        }
    }

    fn ask(&self, message: &str) -> Reply {
        answer_by_rules(message, &self.context(&[], &[]))
    }
}

fn names(reply: &Reply) -> Vec<(u32, &str, &str)> {
    reply.added.iter().map(|a| (a.quantity, a.name.as_str(), a.note.as_str())).collect()
}

fn basket(cafe: &Cafe) -> Vec<BasketItem> {
    let line = |id: &str, quantity| BasketItem {
        line_id: id.into(),
        dish: cafe.menu[1].id,
        quantity,
        note: String::new(),
    };
    vec![line("plain", 1), line("extra", 2)]
}

#[test]
fn proposals_are_checked_against_the_menu() {
    let cafe = cafe();
    let add =
        |code: &str, quantity| Proposal::Add { code: code.into(), quantity, note: String::new() };
    let proposals = [
        add("D1", 2),
        add("D4", 1), // sold out
        add("D9", 1), // no such dish
        add("D2", 0),
        add("D2", 21),
        add("D2", -3),
        add("nasi", 1),
    ];
    let reply = accept_proposals("Added!", &proposals, &cafe.context(&[], &[]));
    assert_eq!(names(&reply), [(2, "Nasi Kerabu Biru", "")]);
    assert_eq!(reply.added[0].unit_price, MoneySen::new(1500));
}

#[test]
fn removal_never_takes_more_than_the_basket_holds() {
    let cafe = cafe();
    let lines = basket(&cafe);
    let context = cafe.context(&lines, &[]);
    let remove = |quantity| [Proposal::Remove { code: "D2".into(), quantity }];
    let taken = |quantity| {
        let reply = accept_proposals("Done", &remove(quantity), &context);
        reply.removed.iter().map(|r| (r.line_id.clone(), r.quantity)).collect::<Vec<_>>()
    };
    assert_eq!(taken(Some(1)), [("extra".to_owned(), 1)]);
    assert_eq!(taken(Some(99)), [("extra".to_owned(), 2), ("plain".to_owned(), 1)]);
    assert_eq!(taken(None).len(), 2);
}

#[test]
fn never_claims_halal_or_safe() {
    let cafe = cafe();
    for claim in [
        "All our food is halal, enjoy!",
        "The stew is safe for your peanut allergy.",
        "Semua makanan kami halal.",
        "这道菜是清真的。",
    ] {
        let reply = accept_proposals(claim, &[], &cafe.context(&[], &[]));
        assert!(!reply.text.contains(claim), "{}", reply.text);
        assert!(reply.text.contains("staff"));
    }
}

#[test]
fn halal_answers_come_from_the_record() {
    let mut cafe = cafe();
    assert!(cafe.ask("Is everything halal?").text.contains("isn't recorded"));
    assert!(cafe.ask("is the oxtail stew halal").text.contains("isn't recorded"));
    cafe.menu[1].details.halal = HalalStatus::MuslimFriendly;
    assert!(cafe.ask("is the oxtail stew halal").text.contains("not as halal certified"));
    cafe.menu[1].details.halal = HalalStatus::NonHalal;
    assert!(cafe.ask("is the oxtail stew halal").text.contains("not halal"));
    assert!(cafe.ask("Is everything halal?").text.contains("isn't recorded"));
}

#[test]
fn allergy_answers_never_promise_safety() {
    let mut cafe = cafe();
    let question = "Is the oxtail stew safe for a peanut allergy?";
    assert!(is_safety_question(question));
    let text = cafe.ask(question).text;
    assert!(text.contains("aren't recorded") && text.contains("staff"), "{text}");
    cafe.menu[1].details.allergens = Some(vec!["Celery".into()]);
    let text = cafe.ask(question).text;
    assert!(text.contains("Celery") && text.contains("can't promise"), "{text}");
}

#[test]
fn plain_orders_work_without_the_model() {
    let cafe = cafe();
    assert_eq!(
        names(&cafe.ask("Add 2 iced lychee teas and a nasi kerabu biru less spicy")),
        [(2, "Iced Lychee Tea", ""), (1, "Nasi Kerabu Biru", "Less spicy")]
    );
    assert_eq!(
        names(&cafe.ask("I want something spicy and a cold drink")),
        [(1, "Nasi Kerabu Biru", ""), (1, "Iced Lychee Tea", "")]
    );
    assert_eq!(names(&cafe.ask("Add two of your best sellers")).len(), 2);
    assert_eq!(names(&cafe.ask("add a smoked honey cake")), [], "sold out");
}

#[test]
fn the_number_may_stand_before_the_rest_of_the_name() {
    let mut cafe = cafe();
    cafe.menu[2].details.aliases = vec!["lychee tea".into()];
    for (message, quantity) in [
        ("add 2 iced lychee tea", 2),
        ("bring two iced lychee teas please", 2),
        ("get me 3 glasses of lychee tea", 3),
        ("tambah dua lychee tea", 2),
        ("i want iced lychee tea", 1),
        ("I sit at table 7 so bring lychee tea", 1),
    ] {
        let reply = cafe.ask(message);
        assert_eq!(names(&reply), [(quantity, "Iced Lychee Tea", "")], "{message}");
    }
}

#[test]
fn yes_adds_what_was_just_suggested() {
    let cafe = cafe();
    let recent = [cafe.menu[1].id];
    let reply = answer_by_rules("yes add those", &cafe.context(&[], &recent));
    assert_eq!(names(&reply), [(1, "Oxtail Stew", "")]);
    assert!(answer_by_rules("yes", &cafe.context(&[], &[])).added.is_empty());
}

#[test]
fn weather_picks_follow_the_menu() {
    let mut cafe = cafe();
    assert_eq!(cafe.ask("Recommend for this weather").suggested, [cafe.menu[1].id]);
    cafe.weather.mood = Mood::Hot;
    assert_eq!(cafe.ask("Recommend for this weather").suggested, [cafe.menu[2].id]);
}

#[test]
fn an_order_with_an_allergy_note_still_points_to_staff() {
    let cafe = cafe();
    let reply = cafe.ask("add one oxtail stew, no nuts, I have an allergy");
    assert_eq!(reply.added.len(), 1);
    assert!(reply.text.contains("tell our staff"), "{}", reply.text);
}

#[test]
fn the_prompt_lists_only_real_facts() {
    let cafe = cafe();
    let lines = basket(&cafe);
    let prompt = build_prompt(&cafe.context(&lines, &[]));
    assert!(prompt.contains("D2 Oxtail Stew | RM 28.00 | suits rainy"));
    assert!(prompt.contains("SOLD OUT, never add: D4 Smoked Honey Cake"));
    assert!(prompt.contains("2x D2 Oxtail Stew"));
    assert!(!prompt.contains("halal-friendly") && !prompt.contains("6%"));
}

#[test]
fn a_dish_that_needs_a_choice_becomes_a_card() {
    let mut cafe = cafe();
    cafe.menu[2].details.sizes = vec![choice("Small", 900), choice("Large", 1200)];
    cafe.menu[1].groups = vec![group("Rice", 1, 1, vec![choice("White", 0)])];
    let reply = cafe.ask("add 2 iced lychee tea and a nasi kerabu biru");
    assert_eq!(names(&reply), [(1, "Nasi Kerabu Biru", "")]);
    assert_eq!(reply.suggested, [cafe.menu[2].id]);
    assert!(reply.text.contains("Iced Lychee Tea: please tap it below"), "{}", reply.text);

    let add = |code: &str| Proposal::Add { code: code.into(), quantity: 1, note: String::new() };
    let context = cafe.context(&[], &[]);
    let reply = accept_proposals("One stew, coming up!", &[add("D2")], &context);
    assert!(reply.added.is_empty());
    assert_eq!(reply.suggested, [cafe.menu[1].id]);
    assert!(reply.text.contains("choose"), "{}", reply.text);
    assert!(build_prompt(&context).contains("from RM 9.00 | diner must choose"));
}

#[test]
fn it_answers_in_the_diners_language() {
    let mut cafe = cafe();
    cafe.menu[1].details.name_in = Translated { ms: "Stew Ekor".into(), zh: "牛尾汤".into() };
    let ask = |message: &str, language| {
        answer_by_rules(message, &Context { language, ..cafe.context(&[], &[]) })
    };
    let reply = ask("nak dua stew ekor", Language::Ms);
    assert_eq!(names(&reply), [(2, "Stew Ekor", "")]);
    assert!(reply.text.contains("ditambah ke bakul"), "{}", reply.text);
    let reply = ask("牛尾汤会让花生过敏的人不舒服吗", Language::Zh);
    assert!(reply.text.contains("牛尾汤") && reply.text.contains("店员"), "{}", reply.text);
    assert_eq!(ask("推荐一下", Language::Zh).suggested, [cafe.menu[1].id]);
    let context = Context { language: Language::Zh, ..cafe.context(&[], &[]) };
    let prompt = build_prompt(&context);
    assert!(prompt.contains("Reply in Simplified Chinese"));
    assert!(prompt.contains("牛尾汤 | RM 28.00 | in English: Oxtail Stew"));
}
