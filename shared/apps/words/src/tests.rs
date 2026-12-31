use super::*;
use std::sync::LazyLock;

static DATA: LazyLock<Vec<u8>> = LazyLock::new(|| std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/words.bin")).unwrap());

fn helper() -> Helper<'static> {
    let h = Helper::new(&DATA);
    assert!(h.on());
    h
}

/// Types `t` letter by letter, as the keys on the screen do (`<`: Backspace).
fn write(h: &mut Helper, t: &str) -> String {
    let mut out = String::new();
    type_on(h, &mut out, t);
    out
}

fn apply(out: &mut String, e: Edit) {
    (0..e.back).for_each(|_| { out.pop(); });
    out.push_str(&e.text);
}

fn type_on(h: &mut Helper, out: &mut String, t: &str) {
    for c in t.chars() {
        let e = if c == '<' { h.back(out) } else { h.typed(out, None, c) };
        match e {
            Some(e) => apply(out, e),
            None if c == '<' => { out.pop(); },
            None => out.push(c),
        }
    }
}

fn shown(h: &mut Helper, before: &str) -> Vec<String> {
    h.look(before, None).iter().map(|o| o.text.clone()).collect()
}

#[test]
fn slips_are_put_right() {
    let pairs = "teh the, hte the, adn and, recieve receive, beleive believe, definately definitely, seperate separate, wierd weird, freind friend, \
        occured occurred, tommorow tomorrow, tomorow tomorrow, untill until, becuase because, thier their, wich which, dont don't, cant can't, \
        didnt didn't, im I'm, i I, ive I've, youre you're, monday Monday, english English, london London, accomodate accommodate, \
        neccessary necessary, goverment government, enviroment environment, begining beginning, writting writing, helo hello, \
        thsi this, taht that, waht what, liek like, knwo know, jsut just, peopel people, hapoy happy, keybaord keyboard, computet computer, \
        tge the, ans and, thid this, wotk work, gopd good, nicr nice, thanka thanks, pleade please, ofthe of, alot a, realy really, \
        adress address, calender calendar, grammer grammar, tounge tongue, succesful successful, publically publicly, wether whether, \
        diffrent different, intresting interesting, probaly probably, suprise surprise, tenis tennis, youtube YouTube, iphone iPhone";
    let mut wrong = vec![];
    let all: Vec<_> = pairs.split(", ").map(|p| p.trim().split_once(' ').unwrap()).collect();
    for (slip, meant) in &all {
        let got = write(&mut helper(), &format!("{slip} "));
        if got.split(' ').next() != Some(meant) {
            wrong.push(format!("{slip}: {got}not {meant}"));
        }
    }
    // (wether and calender are words.)
    assert!(wrong.len() <= 2, "{} of {}: {wrong:#?}", wrong.len(), all.len());
}

#[test]
fn right_words_stay() {
    let t = "The quick brown fox jumps over the lazy dog, and its colour is grey or gray; she'll realise the driver's kernel was compiled on a \
        laptop. My email may be late, will bill go to turkey? Kerala chai, ghee, naan and biryani! Rust cargo async Vec struct stdio. \
        We organise the organize, favourite favorite café, 3rd 10am x86 foo_bar http://exampel.com me@exmaple.org C:\\Usres teh-thing NASA HTML \
        Zarus OS McDonald iPhone Srinivasan ";
    let got = write(&mut helper(), t);
    let changed: Vec<_> = t.split_whitespace().zip(got.split_whitespace()).filter(|(a, b)| a != b).collect();
    // (Names and signs that no list has may still be taken for slips.)
    assert!(changed.is_empty(), "{changed:?}");
}

#[test]
fn offers_go_on_from_what_is_typed() {
    let mut h = helper();
    assert_eq!(shown(&mut h, "tomor"), ["tomor", "tomorrow", "tomorrows"]);
    assert_eq!(shown(&mut h, "Tomor")[1], "Tomorrow");
    assert_eq!(shown(&mut h, "TOMOR")[1], "TOMORROW");
    assert!(shown(&mut h, "keyb").contains(&"keyboard".into()));
    assert!(shown(&mut h, "good mor").contains(&"morning".into()));
    assert_eq!(shown(&mut h, "thank "), ["you", "the", "all"]);
    assert!(shown(&mut h, "thank you.\n").is_empty() && shown(&mut h, "").is_empty() && shown(&mut h, "me@ex").is_empty());
    // In the middle of a word nothing is offered.
    assert!(h.look("tomor", Some('r')).is_empty());
    // Right when typed, never offered.
    assert!(shown(&mut h, "fuc").iter().skip(1).all(|w| !w.starts_with("fuck")));
    assert_eq!(write(&mut h, "fuck "), "fuck ");
}

#[test]
fn a_suggestion_makes_room_for_a_sign() {
    let mut h = helper();
    let mut t = String::from("see you tomor");
    let k = shown(&mut h, &t).iter().position(|w| w == "tomorrow").unwrap();
    let e = h.pick(&t, k).unwrap();
    apply(&mut t, e);
    assert_eq!(t, "see you tomorrow ");
    type_on(&mut h, &mut t, "! ok ,");
    assert_eq!(t, "see you tomorrow! ok ,");
}

#[test]
fn backspace_brings_back_what_was_typed_for_good() {
    let mut h = helper();
    let mut t = write(&mut h, "teh ");
    assert_eq!(t, "the ");
    type_on(&mut h, &mut t, "<");
    assert_eq!(t, "teh ");
    type_on(&mut h, &mut t, "teh <");
    assert_eq!(t, "teh teh");
    let kept = h.lessons();
    assert_eq!(kept[0], Lesson { before: None, word: "teh".into(), sure: true });
    // The caret moved in between: Backspace is only that.
    let mut h = helper();
    let t = write(&mut h, "teh ");
    h.moved();
    assert_eq!(h.back(&t), None);
}

#[test]
fn words_and_pairs_are_learned() {
    let mut h = helper();
    write(&mut h, "zorbla zorbla ");
    assert!(shown(&mut h, "zorb").contains(&"zorbla".into()));
    write(&mut h, "blue zorbla blue zorbla ");
    assert_eq!(shown(&mut h, "blue ")[0], "zorbla");
    // As the desktop keeps it.
    let mut l = Learned::default();
    h.lessons().iter().for_each(|k| l.learn(k));
    assert_eq!(l, h.learned);
    assert_eq!(Learned::from_text(&l.text()), l);
    assert_eq!(l.count(), 1);
    // Off: nothing is.
    let mut h = helper();
    h.wants = SUGGEST | CORRECT;
    write(&mut h, "zorbla zorbla blue zorbla ");
    assert!(h.lessons().is_empty() && h.learned.is_empty());
}

#[test]
fn switched_off_it_leaves_all_as_it_is() {
    let mut h = helper();
    h.wants = SUGGEST;
    assert_eq!(write(&mut h, "teh "), "teh ");
    assert!(shown(&mut h, "teh").contains(&"the".into()));
    h.wants = 0;
    assert!(!h.on() && shown(&mut h, "teh").is_empty());
}

#[test]
fn broken_files_do_no_harm() {
    assert!(Dict::new(b"").is_none() && Dict::new(b"LZWORDS1").is_none() && Dict::new(&DATA[..DATA.len() - 1]).is_none());
    let mut d = DATA.clone();
    let mut seed = 7u32;
    for _ in 0..20_000 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let at = 24 + seed as usize % (d.len() - 24);
        d[at] = (seed >> 16) as u8;
    }
    let mut h = Helper::new(&d);
    write(&mut h, "teh quick borwn fox jumpd over ");
}

#[test]
fn it_is_quick() {
    for b in ["good mor", "good m", "how a", "I w", "th", "see y", "wher", "tomor", "wotk", "I am g"] {
        println!("{b}: {:?}", shown(&mut helper(), b));
    }
    let mut h = helper();
    let t = std::time::Instant::now();
    for w in ["accomodation", "definately", "th", "keybaord", "wher", "interestinh"] {
        h.look(w, None);
    }
    println!("{:?} a word", t.elapsed() / 6);
    assert!(t.elapsed().as_millis() < 300);
}

#[test]
fn a_bar_beside_the_text_offers_other_words_only() {
    let mut h = helper();
    (h.others, h.wants) = (true, SUGGEST);
    let s = shown(&mut h, "good mor");
    assert_eq!(s.len(), OFFERS);
    assert!(s.contains(&"morning".into()) && !s.contains(&"mor".into()), "{s:?}");
    assert!(!shown(&mut h, "the").contains(&"the".into()));
    let k = shown(&mut h, "Good Mor").iter().position(|t| t == "Morning").unwrap();
    assert_eq!(h.pick("Good Mor", k), Some(Edit { back: 3, text: "Morning ".into() }));
}
