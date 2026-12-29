#![allow(warnings, clippy::all)]
use ardia_state::actions::{Action, NewTab, ProfileLane, ProfilePatch};
use ardia_state::model::TabPin;
use ardia_state::{ProfileId, TabId, WindowId};

use super::rebase_tests::{create_profile, default_profile, pinned_set};
use super::tests::{Mac, mac, open_win, pstr, tmp};

const MAIL: &str = "https://mail.example/";
const NEWS: &str = "https://news.example/";

fn edit(m: &Mac, action: Action) {
    let before = m.store.snapshot();
    m.store.dispatch(action).unwrap();
    m.engine.note_pin_choices(&before, &m.store.snapshot());
}

fn share_top_apps(m: &Mac, with: &ProfileId) {
    let home = default_profile();
    edit(
        m,
        Action::ShareProfileData {
            profile: with.clone(),
            with: home.clone(),
        },
    );
    for profile in [home, with.clone()] {
        let patch = ProfilePatch {
            share_top_apps: Some(true),
            ..ProfilePatch::default()
        };
        edit(m, Action::UpdateProfile { profile, patch });
    }
}

fn pin_page(m: &Mac, window: WindowId, url: &str, pin: TabPin) -> TabId {
    let tab = NewTab {
        url: Some(url.into()),
        ..NewTab::default()
    };
    let made = m.store.dispatch(Action::NewTab { window, tab }).unwrap();
    let id = made.tab.unwrap();
    let tab = id.clone();
    edit(
        m,
        Action::SetPin {
            tab,
            pin: Some(pin),
        },
    );
    id
}

fn window_on_only_mail(m: &Mac, pin: TabPin) -> (WindowId, TabId) {
    let win = open_win(&m.store, &default_profile(), None);
    let mail = pin_page(m, win.clone(), MAIL, pin);
    let mut tabs = m.store.snapshot().windows[&win].tab_ids.to_vec();
    tabs.retain(|t| *t != mail);
    edit(
        m,
        Action::CloseTabs {
            tabs,
            last_closes_window: false,
        },
    );
    (win, mail)
}

#[test]
fn a_pin_moved_to_another_profile_stays_in_the_other_window_and_on_the_other_device() {
    let mut lost = Vec::new();
    for (pin, shared) in [
        (TabPin::TILE, true),
        (TabPin::TILE, false),
        (TabPin::Row, false),
    ] {
        let case = format!("{pin:?}, shared Top Apps {shared}");
        let (folder, a, b) = (tmp(), mac("pc-a"), mac("pc-b"));
        let home = default_profile();
        let work = create_profile(&a.store, "Work");
        if shared {
            share_top_apps(&a, &work);
        }
        let (_, mail) = window_on_only_mail(&a, pin);
        let kept = open_win(&a.store, &home, None);
        let path = pstr(folder.path());
        a.engine.turn_on(&path).unwrap();
        a.cycles(2);
        b.engine.enter_phrase(&path, &a.words()).unwrap();
        let both = || {
            for _ in 0..3 {
                b.cycles(1);
                a.cycles(1);
            }
        };
        both();
        open_win(&b.store, &home, None);
        both();
        assert!(pinned_set(&b.store, &home).contains(MAIL), "{case}");
        edit(
            &a,
            Action::MoveTabsToProfile {
                tabs: vec![mail],
                profile: work.clone(),
                before: None,
                background: false,
            },
        );
        both();
        pin_page(&a, kept.clone(), NEWS, TabPin::Row);
        both();
        assert!(pinned_set(&a.store, &work).contains(MAIL), "{case}");
        let there = pinned_set(&b.store, &home);
        assert!(there.contains(NEWS), "{case}: a later pin arrives");
        if !there.contains(MAIL) {
            lost.push(format!("{case}: the other device"));
        }
        let s = a.store.snapshot();
        let mut here = s.windows[&kept].tab_ids.iter().map(|t| &s.tabs[t]);
        if !here.any(|t| t.profile_id == home && t.pin.is_some() && t.pin_home() == MAIL) {
            lost.push(format!("{case}: the other window"));
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
}

#[test]
fn a_tab_opened_behind_in_another_profile_keeps_a_shared_top_app_on_both_devices() {
    let mut wrong = Vec::new();
    for there_shares in [true, false] {
        for unpin in ["never", "before", "after"] {
            let case = format!("the other device shares {there_shares}, unpinned {unpin}");
            let (folder, a, b) = (tmp(), mac("pc-a"), mac("pc-b"));
            let home = default_profile();
            let work = create_profile(&a.store, "Work");
            share_top_apps(&a, &work);
            let (win, mail) = window_on_only_mail(&a, TabPin::TILE);
            let path = pstr(folder.path());
            a.engine.turn_on(&path).unwrap();
            a.cycles(2);
            let work_there = create_profile(&b.store, "Work");
            if there_shares {
                share_top_apps(&b, &work_there);
            }
            b.engine.enter_phrase(&path, &a.words()).unwrap();
            let both = || {
                for _ in 0..4 {
                    b.cycles(1);
                    a.cycles(1);
                }
            };
            both();
            open_win(&b.store, &home, None);
            open_win(&b.store, &work_there, None);
            both();
            let places = [
                ("here, Personal", &a, &home),
                ("here, Work", &a, &work),
                ("there, Personal", &b, &home),
                ("there, Work", &b, &work_there),
            ];
            let holding = || {
                let has =
                    |(_, m, p): &(&str, &Mac, &ProfileId)| pinned_set(&m.store, p).contains(MAIL);
                let held = places.iter().filter(|place| has(place));
                held.map(|(name, ..)| *name).collect::<Vec<_>>()
            };
            assert_eq!(holding().len(), 4, "{case}: Mail is everywhere first");
            let unpin_mail = || {
                let tab = mail.clone();
                edit(&a, Action::SetPin { tab, pin: None });
                both();
            };
            if unpin == "before" {
                unpin_mail();
            }
            let tab = NewTab {
                url: Some(NEWS.into()),
                profile: Some(work.clone()),
                background: true,
                ..NewTab::default()
            };
            edit(&a, Action::NewTab { window: win, tab });
            both();
            if unpin == "after" && holding().len() == 4 {
                unpin_mail();
            }
            let want = if unpin == "never" { 4 } else { 0 };
            if holding().len() != want {
                wrong.push(format!("{case}: Mail is pinned in {:?}", holding()));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_shared_top_app_moved_to_another_profile_stays_one_on_both_devices() {
    let mut wrong = Vec::new();
    for keeps in [false, true] {
        for background in [false, true] {
            let case = format!("another tab stays {keeps}, background {background}");
            let (folder, a, b) = (tmp(), mac("pc-a"), mac("pc-b"));
            let home = default_profile();
            let work = create_profile(&a.store, "Work");
            share_top_apps(&a, &work);
            let (win, mail) = window_on_only_mail(&a, TabPin::TILE);
            if keeps {
                let tab = NewTab {
                    url: Some(NEWS.into()),
                    background: true,
                    ..NewTab::default()
                };
                edit(&a, Action::NewTab { window: win, tab });
            }
            let path = pstr(folder.path());
            a.engine.turn_on(&path).unwrap();
            a.cycles(2);
            let work_there = create_profile(&b.store, "Work");
            share_top_apps(&b, &work_there);
            b.engine.enter_phrase(&path, &a.words()).unwrap();
            let both = || {
                for _ in 0..4 {
                    b.cycles(1);
                    a.cycles(1);
                }
            };
            both();
            open_win(&b.store, &home, None);
            open_win(&b.store, &work_there, None);
            both();
            let holding = || {
                let has = |m: &Mac, p: &ProfileId| {
                    let s = m.store.snapshot();
                    let shown = s.tabs.values().filter(|t| t.profile_id == *p);
                    let pinned = shown.filter(|t| t.pin.is_some() && t.pin_home() == MAIL);
                    let aside = s.persisted.parked_pins.get(p).into_iter();
                    let aside = aside.flat_map(|park| &park.tabs);
                    pinned.count() + aside.filter(|t| t.snapshot.url == MAIL).count()
                };
                [
                    has(&a, &home),
                    has(&a, &work),
                    has(&b, &home),
                    has(&b, &work_there),
                ]
            };
            assert_eq!(holding(), [1; 4], "{case}: Mail is once everywhere first");
            edit(
                &a,
                Action::MoveTabsToProfile {
                    tabs: vec![mail],
                    profile: work.clone(),
                    before: None,
                    background,
                },
            );
            both();
            if holding() != [1; 4] {
                wrong.push(format!("{case}: {:?}", holding()));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_top_app_brought_into_a_sharing_profile_reaches_the_other_device_once() {
    const CHAT: &str = "https://chat.example/";
    for b_shows in ["both", "Personal", "Work"] {
        let (folder, a, b) = (tmp(), mac("pc-a"), mac("pc-b"));
        let home = default_profile();
        let work = create_profile(&a.store, "Work");
        share_top_apps(&a, &work);
        let away = create_profile(&a.store, "Away");
        let (one, _) = window_on_only_mail(&a, TabPin::TILE);
        open_win(&a.store, &work, Some(NEWS));
        let tab = NewTab {
            url: Some(CHAT.into()),
            profile: Some(away),
            background: true,
            ..NewTab::default()
        };
        let made = a.store.dispatch(Action::NewTab { window: one, tab });
        let chat = made.unwrap().tab.unwrap();
        let pin = Some(TabPin::TILE);
        let tab = chat.clone();
        edit(&a, Action::SetPin { tab, pin });
        let path = pstr(folder.path());
        a.engine.turn_on(&path).unwrap();
        a.cycles(2);
        let there = create_profile(&b.store, "Work");
        share_top_apps(&b, &there);
        b.engine.enter_phrase(&path, &a.words()).unwrap();
        let both = || {
            for _ in 0..4 {
                b.cycles(1);
                a.cycles(1);
            }
        };
        both();
        if b_shows != "Work" {
            open_win(&b.store, &home, None);
        }
        if b_shows != "Personal" {
            open_win(&b.store, &there, Some(NEWS));
        }
        both();
        let most = |m: &Mac, p: &ProfileId| {
            let s = m.store.snapshot();
            let mine = |id: &TabId| s.tabs[id].profile_id == *p;
            let chats = |ids: &[TabId]| {
                let ids = ids
                    .iter()
                    .filter(|id| mine(id) && s.tabs[*id].pin.is_some());
                ids.filter(|id| s.tabs[*id].pin_home() == CHAT).count()
            };
            let windows = s.windows.values().map(|w| &w.tab_ids);
            let shown: Vec<_> = windows.filter(|ids| ids.iter().any(mine)).collect();
            let aside = s.persisted.parked_pins.get(p).into_iter();
            let aside = aside.flat_map(|park| &park.tabs);
            let aside = aside.filter(|t| t.snapshot.url == CHAT).count();
            if shown.is_empty() {
                vec![aside]
            } else {
                shown.into_iter().map(|ids| chats(ids)).collect()
            }
        };
        let everywhere =
            || [(&a, &home), (&a, &work), (&b, &home), (&b, &there)].map(|(m, p)| most(m, p));
        let all_are = |n: usize| everywhere().iter().flatten().all(|have| *have == n);
        edit(
            &a,
            Action::MoveTabsToProfile {
                tabs: vec![chat],
                profile: work.clone(),
                before: None,
                background: false,
            },
        );
        both();
        assert!(all_are(1), "B shows {b_shows}: {:?}", everywhere());
        let settled = [&a, &b].map(|m| m.store.snapshot().session_json());
        both();
        let later = [&a, &b].map(|m| m.store.snapshot().session_json());
        assert_eq!(
            settled, later,
            "B shows {b_shows}: nothing goes back and forth"
        );
    }
}
#[test]
fn a_top_app_survives_its_last_window_and_a_move_on_both_devices() {
    let mut wrong = Vec::new();
    for (step, want, shown) in [
        ("closed", [1; 4], &["both", "Personal", "Work"][..]),
        ("moved to Away", [1; 4], &["both", "Personal", "Work"]),
        ("moved to Away in the background", [0; 4], &["both"]),
    ] {
        for b_shows in shown.iter().copied() {
            let case = format!("{step}, B shows {b_shows}");
            let (folder, a, b) = (tmp(), mac("pc-a"), mac("pc-b"));
            let home = default_profile();
            let work = create_profile(&a.store, "Work");
            share_top_apps(&a, &work);
            let away = create_profile(&a.store, "Away");
            let (window, mail) = window_on_only_mail(&a, TabPin::TILE);
            let two = open_win(&a.store, &work, Some(NEWS));
            if step == "closed" {
                let s = a.store.snapshot();
                let mut copies = s.windows[&two].tab_ids.iter();
                let copy = copies.find(|id| s.tabs[*id].url == MAIL).unwrap().clone();
                edit(
                    &a,
                    Action::DropTabsInProfile {
                        tabs: vec![copy],
                        profile: work.clone(),
                        before: None,
                        lane: ProfileLane::Row,
                    },
                );
                let (tab, pin) = (mail.clone(), Some(TabPin::TILE));
                edit(&a, Action::SetPin { tab, pin });
            }
            let path = pstr(folder.path());
            a.engine.turn_on(&path).unwrap();
            a.cycles(2);
            let there = create_profile(&b.store, "Work");
            share_top_apps(&b, &there);
            b.engine.enter_phrase(&path, &a.words()).unwrap();
            let both = || {
                for _ in 0..4 {
                    b.cycles(1);
                    a.cycles(1);
                }
            };
            both();
            if b_shows != "Work" {
                open_win(&b.store, &home, None);
            }
            if b_shows != "Personal" {
                open_win(&b.store, &there, Some(NEWS));
            }
            both();
            let holding = || {
                let has = |m: &Mac, p: &ProfileId| {
                    let s = m.store.snapshot();
                    let shown = s.tabs.values().filter(|t| t.profile_id == *p);
                    let pinned = shown.filter(|t| t.pin.is_some() && t.pin_home() == MAIL);
                    let aside = s.persisted.parked_pins.get(p).into_iter();
                    let aside = aside.flat_map(|park| &park.tabs);
                    pinned.count() + aside.filter(|t| t.snapshot.url == MAIL).count()
                };
                [
                    has(&a, &home),
                    has(&a, &work),
                    has(&b, &home),
                    has(&b, &there),
                ]
            };
            assert_eq!(holding(), [1; 4], "{case}: Mail is once everywhere first");
            if step == "closed" {
                edit(&a, Action::CloseWindow { window });
            } else {
                edit(
                    &a,
                    Action::MoveTabsToProfile {
                        tabs: vec![mail],
                        profile: away,
                        before: None,
                        background: step.ends_with("background"),
                    },
                );
            }
            both();
            if holding() != want {
                wrong.push(format!("{case}: {:?}", holding()));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

const PAGES: [&str; 5] = ["https://p0.example/", "https://p1.example/", "https://p2.example/", "https://p3.example/", "https://p4.example/"];
const MOVED: &str = "https://moved.example/";

struct Rig {
    folder: tempfile::TempDir,
    m: Vec<Mac>,
    p: Vec<ProfileId>,
    away: Vec<bool>,
}

type Held = std::collections::BTreeMap<String, usize>;

impl Rig {
    fn new(kind: &str, pins: usize, hidden: &[bool], share: bool) -> Rig {
        let folder = tmp();
        let m: Vec<Mac> = (0..hidden.len()).map(|n| mac(&format!("pc-{n}"))).collect();
        let p: Vec<ProfileId> = m.iter().map(|m| create_profile(&m.store, "Work")).collect();
        let away = vec![false; m.len()];
        let mut rig = Rig { folder, m, p, away };
        for d in 0..rig.m.len() {
            if share { share_top_apps(&rig.m[d], &rig.p[d]); }
            open_win(&rig.m[d].store, &default_profile(), Some("https://filler.example/"));
        }
        rig.show(0);
        for url in &PAGES[..pins] { rig.pin(0, url, kind); }
        let path = pstr(rig.folder.path());
        rig.m[0].engine.turn_on(&path).unwrap();
        rig.m[0].cycles(2);
        for m in &rig.m[1..] { m.engine.enter_phrase(&path, &rig.m[0].words()).unwrap(); }
        rig.sync(4);
        for d in 1..rig.m.len() { rig.show(d); }
        rig.sync(3);
        for d in 0..rig.m.len() { if hidden[d] { rig.hide(d); } }
        rig.sync(3);
        rig
    }
    fn sync(&self, rounds: usize) {
        for _ in 0..rounds { for d in 0..self.m.len() { if !self.away[d] { self.m[d].cycles(1); } } }
    }
    fn windows(&self, d: usize) -> Vec<WindowId> {
        let s = self.m[d].store.snapshot();
        s.windows.values().filter(|w| w.profile_id == self.p[d]).map(|w| w.id.clone()).collect()
    }
    fn hide(&self, d: usize) {
        for window in self.windows(d) { edit(&self.m[d], Action::CloseWindow { window }); }
    }
    fn show(&self, d: usize) {
        if self.windows(d).is_empty() { open_win(&self.m[d].store, &self.p[d], Some("https://front.example/")); }
    }
    fn find(&self, d: usize, url: &str) -> Option<TabId> {
        let s = self.m[d].store.snapshot();
        let members = crate::adapters::pinned::pinned_members(&s);
        let mut found = s.tabs.values().filter(|t| t.profile_id == self.p[d] && t.pin_home() == url);
        found.find(|t| t.pin.is_some() || members.contains(&t.id)).map(|t| t.id.clone())
    }
    fn act(&self, d: usize, action: Action) {
        let before = self.m[d].store.snapshot();
        if self.m[d].store.dispatch(action).is_ok() { self.m[d].engine.note_pin_choices(&before, &self.m[d].store.snapshot()); }
    }
    fn must(&self, d: usize, action: Action) {
        let before = self.m[d].store.snapshot();
        self.m[d].store.dispatch(action).expect("the step works");
        self.m[d].engine.note_pin_choices(&before, &self.m[d].store.snapshot());
    }
    fn unpin(&self, d: usize, url: &str) -> bool {
        let Some(tab) = self.find(d, url) else { return false };
        let member = self.m[d].store.snapshot().tabs[&tab].pin.is_none();
        self.act(d, if member { Action::RemoveFromGroups { tabs: vec![tab] } } else { Action::SetPin { tab, pin: None } });
        for _ in 0..5 { if let Some(tab) = self.find(d, url) { self.act(d, Action::RemoveFromGroups { tabs: vec![tab] }); } }
        assert!(self.find(d, url).is_none(), "still pinned");
        true
    }
    fn pin(&self, d: usize, url: &str, kind: &str) -> bool {
        let Some(window) = self.windows(d).first().cloned() else { return false };
        if self.find(d, url).is_some() { return false; }
        let s = self.m[d].store.snapshot();
        let open = s.tabs.values().find(|t| t.profile_id == self.p[d] && t.url == url).map(|t| t.id.clone());
        let tab = open.unwrap_or_else(|| {
            let tab = NewTab { url: Some(url.into()), ..NewTab::default() };
            self.m[d].store.dispatch(Action::NewTab { window, tab }).unwrap().tab.unwrap()
        });
        self.act(d, match kind {
            "folder" => Action::GroupTabs { tabs: vec![tab], name: "Folder".into(), pinned: true },
            "row" => Action::SetPin { tab, pin: Some(TabPin::Row) },
            _ => Action::SetPin { tab, pin: Some(TabPin::TILE) },
        });
        true
    }
    fn restart(&mut self, d: usize) {
        use ardia_state::persistence::session::{LoadOptions, session_from_doc};
        let serde_json::Value::Object(doc) = self.m[d].store.snapshot().to_session_value() else { panic!("no session") };
        let (data, _) = session_from_doc(doc, LoadOptions::default());
        let state = ardia_state::BrowserState::from_session(data, 1_795_000_500_000);
        let ids = ardia_state::ids::IdGen::with_launch(&format!("again-{}", uuid::Uuid::new_v4().simple()));
        self.m[d].engine.shutdown();
        self.m[d].store = std::sync::Arc::new(ardia_state::BrowserStore::in_memory(state, ids));
        self.m[d].engine = super::tests::open_engine(self.m[d].data.path(), self.m[d].store.clone(), &self.m[d].name);
    }
    fn held(&self, d: usize) -> Held {
        let s = self.m[d].store.snapshot();
        let members = crate::adapters::pinned::pinned_members(&s);
        let mut out = Held::new();
        for t in s.tabs.values().filter(|t| t.profile_id == self.p[d] && (t.pin.is_some() || members.contains(&t.id))) {
            *out.entry(t.pin_home().to_owned()).or_default() += 1;
        }
        for t in s.persisted.parked_pins.get(&self.p[d]).into_iter().flat_map(|k| &k.tabs) {
            *out.entry(t.snapshot.pinned_url.clone().unwrap_or_else(|| t.snapshot.url.clone())).or_default() += 1;
        }
        out
    }
    fn verdict(&self, must: &[&str], gone: &[&str]) -> Vec<&'static str> {
        let all: Vec<Held> = (0..self.m.len()).map(|d| self.held(d)).collect();
        let mut out = Vec::new();
        if all.iter().any(|h| must.iter().any(|u| !h.contains_key(*u))) { out.push("LOST"); }
        if all.iter().any(|h| gone.iter().any(|u| h.contains_key(*u))) { out.push("BACK"); }
        if all.iter().any(|h| h.values().any(|n| *n > 1)) { out.push("TWICE"); }
        if all.windows(2).any(|x| x[0] != x[1]) { out.push("DIFFER"); }
        out
    }
    fn busy(&self) -> bool {
        let files = || -> std::collections::HashSet<_> { super::tests::folder_files(self.folder.path()).into_iter().collect() };
        self.sync(6);
        let known = files();
        self.sync(3);
        files() != known
    }
}

const EVENTS: [&str; 12] = ["unpinned", "into a folder", "renamed", "another address", "row and Top App", "unpinned and pinned again at once", "unpinned, sent, pinned again", "unpinned, B pins another", "unpinned, B renames it", "unpinned on both", "unpinned, another one pinned", "nothing"];

fn danger(event: &str, kind: &str, pins: usize, hidden: bool, how: &str) -> String {
    let mut rig = Rig::new(kind, pins, &[false, hidden], false);
    let url = PAGES[0];
    let mut must: Vec<&str> = PAGES[1..pins].to_vec();
    let mut gone: Vec<&str> = Vec::new();
    let files = |rig: &Rig| super::tests::folder_files(rig.folder.path());
    let known = files(&rig);
    let tab = rig.find(0, url).expect("the pin");
    if let "unpinned, B pins another" | "unpinned, B renames it" | "unpinned on both" = event {
        rig.show(1);
        match event {
            "unpinned, B pins another" => { rig.pin(1, PAGES[4], kind); must.push(PAGES[4]); }
            "unpinned on both" => { rig.unpin(1, url); }
            _ => { let tab = rig.find(1, url).expect("B's pin"); rig.act(1, Action::RenameTab { tab, title: Some("Mine".into()) }); }
        }
        if hidden { rig.hide(1); }
    }
    match event {
        "into a folder" => {
            rig.pin(0, PAGES[3], "folder");
            let new = rig.find(0, PAGES[3]).expect("the new folder");
            let group = rig.m[0].store.snapshot().groups.values().find(|g| g.tab_ids.contains(&new)).expect("a folder").id.clone();
            rig.must(0, Action::DropIntoGroup { group, tabs: vec![tab] });
            must.push(url);
            must.push(PAGES[3]);
        }
        "renamed" => { rig.must(0, Action::RenameTab { tab, title: Some("Name".into()) }); must.push(url); }
        "another address" => { rig.must(0, Action::SetPinnedUrl { tab, url: Some(MOVED.into()) }); must.push(MOVED); gone.push(url); }
        "row and Top App" => { rig.must(0, Action::SetPin { tab, pin: Some(if kind == "row" { TabPin::TILE } else { TabPin::Row }) }); must.push(url); }
        "nothing" => must.push(url),
        "unpinned, B renames it" => { rig.unpin(0, url); }
        _ => {
            rig.unpin(0, url);
            match event {
                "unpinned and pinned again at once" => { rig.pin(0, url, kind); must.push(url); }
                "unpinned, sent, pinned again" => { rig.m[0].cycles(1); rig.pin(0, url, kind); must.push(url); }
                "unpinned, another one pinned" => { rig.pin(0, PAGES[3], kind); must.push(PAGES[3]); gone.push(url); }
                _ => gone.push(url),
            }
        }
    }
    rig.m[0].cycles(1);
    let aside = tmp();
    match how {
        "restart" => rig.restart(1),
        "late" | "half" => {
            let new: Vec<_> = files(&rig).into_iter().filter(|f| !known.contains(f)).collect();
            for f in new {
                let kept = aside.path().join("kept");
                std::fs::copy(&f, &kept).unwrap();
                if how == "late" { std::fs::remove_file(&f).unwrap(); } else {
                    let bytes = std::fs::read(&f).unwrap();
                    std::fs::write(&f, &bytes[..bytes.len() / 2]).unwrap();
                }
                rig.m[1].cycles(2);
                std::fs::copy(&kept, &f).unwrap();
            }
        }
        _ => {}
    }
    rig.sync(4);
    let mut out = vec![format!("{:?}", rig.verdict(&must, &gone))];
    if rig.busy() { out.push("BUSY".into()); }
    for d in 0..2 { rig.restart(d); }
    rig.sync(4);
    rig.show(1);
    rig.sync(3);
    rig.hide(1);
    rig.sync(4);
    out.push(format!("restart {:?}", rig.verdict(&must, &gone)));
    if rig.busy() { out.push("BUSY".into()); }
    out.join(" ")
}

#[test]
fn danger_table() {
    use rayon::prelude::*;
    let mut cases = Vec::new();
    for event in EVENTS { for kind in ["Top App", "row", "folder"] { for pins in [1, 2] { for hidden in [true, false] { for how in ["plain", "restart", "late", "half"] { cases.push((event, kind, pins, hidden, how)); } } } } }
    let rows: Vec<String> = cases.par_iter().map(|(event, kind, pins, hidden, how)| std::panic::catch_unwind(|| danger(event, kind, *pins, *hidden, how)).unwrap_or("PANIC".into())).collect();
    for (case, row) in cases.iter().zip(&rows) { println!("CASE danger {case:?} | {row}"); }
}

#[test]
fn three_devices_table() {
    for kind in ["Top App", "row", "folder"] { for hidden in [[false, true, false], [false, true, true], [false, false, true]] { for c in ["did nothing", "pinned another", "renamed it", "unpinned it"] {
        let run = || {
            let mut rig = Rig::new(kind, 1, &hidden, false);
            rig.away[2] = true;
            rig.unpin(0, PAGES[0]);
            rig.sync(4);
            let (mut must, mut gone) = (Vec::new(), vec![PAGES[0]]);
            if c != "did nothing" {
                rig.show(2);
                match c {
                    "pinned another" => { rig.pin(2, PAGES[4], kind); must.push(PAGES[4]); }
                    "unpinned it" => { rig.unpin(2, PAGES[0]); }
                    _ => { gone.clear(); if let Some(tab) = rig.find(2, PAGES[0]) { rig.act(2, Action::RenameTab { tab, title: Some("Mine".into()) }); } }
                }
                if hidden[2] { rig.hide(2); }
            }
            rig.restart(2);
            rig.away[2] = false;
            rig.sync(6);
            let first = rig.verdict(&must, &gone);
            let busy = rig.busy();
            for d in 0..3 { rig.restart(d); }
            rig.sync(4);
            format!("{first:?}{} restart {:?}", if busy { " BUSY" } else { "" }, rig.verdict(&must, &gone))
        };
        println!("CASE three {kind}, hidden {hidden:?}, C was offline and {c} | {}", run());
    } } }
}

struct Dice(u64);
impl Dice {
    fn n(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
}

fn walk(seed: u64) -> (Vec<&'static str>, String) {
    let mut r = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..6 { r.n(2); }
    let kinds = ["Top App", "row", "folder"];
    let hidden = [r.n(3) == 0, r.n(2) == 0, r.n(2) == 0];
    let (kind, pins, share) = (kinds[r.n(3)], 1 + r.n(2), r.n(4) == 0);
    let mut rig = Rig::new(kind, pins, &hidden, share);
    let mut log = vec![format!("{kind} x{pins}, hidden {hidden:?}, share {share}")];
    let mut touched = std::collections::HashSet::new();
    let mut last: std::collections::HashMap<&str, bool> = PAGES[..pins].iter().map(|u| (*u, true)).collect();
    let mut waiting: Vec<(usize, &str)> = Vec::new();
    let mut unclear = std::collections::HashSet::new();
    for _ in 0..5 + r.n(12) {
        let (op, d, url, kind) = (r.n(14), r.n(3), PAGES[r.n(3)], kinds[r.n(3)]);
        if op <= 6 && rig.find(d, url).is_some() | (op == 3 || op == 4) {
            if waiting.iter().any(|(by, u)| *by != d && *u == url) { unclear.insert(url); }
            waiting.push((d, url));
        }
        match op {
            0..=2 => if rig.unpin(d, url) { touched.insert(url); last.insert(url, false); log.push(format!("unpin {d} {url}")); },
            3 | 4 => if rig.pin(d, url, kind) { last.insert(url, true); log.push(format!("pin {d} {url} {kind}")); },
            5 => if let Some(tab) = rig.find(d, url) { rig.act(d, Action::RenameTab { tab, title: Some(format!("n{}", r.n(9))) }); log.push(format!("rename {d} {url}")); },
            6 => if let Some(tab) = rig.find(d, url) { rig.act(d, Action::GroupTabs { tabs: vec![tab], name: "Made".into(), pinned: true }); log.push(format!("folder {d} {url}")); },
            7 => { rig.hide(d); log.push(format!("hide {d}")); }
            8 => { rig.show(d); log.push(format!("show {d}")); }
            9 => { rig.away[d] = !rig.away[d]; log.push(format!("offline {d} {}", rig.away[d])); }
            10 => { rig.restart(d); log.push(format!("restart {d}")); }
            _ => { let away = rig.away.clone(); let rounds = 1 + r.n(3); rig.sync(rounds); if !away.contains(&true) && rounds > 1 { waiting.clear(); } log.push("sync".into()); }
        }
    }
    rig.away = vec![false; 3];
    rig.sync(8);
    let must: Vec<&str> = PAGES[..pins].iter().copied().filter(|u| !touched.contains(u)).collect();
    let gone: Vec<&str> = last.iter().filter(|(u, on)| !**on && !unclear.contains(*u)).map(|(u, _)| *u).collect();
    let mut out = rig.verdict(&must, &gone);
    if rig.busy() { out.push("BUSY"); }
    for d in 0..3 { rig.restart(d); }
    rig.sync(5);
    for bad in rig.verdict(&must, &gone) { if !out.contains(&bad) { out.push(match bad { "LOST" => "LOST AFTER A RESTART", "BACK" => "BACK AFTER A RESTART", "TWICE" => "TWICE AFTER A RESTART", _ => "DIFFER AFTER A RESTART" }); } }
    (out, log.join("; "))
}

#[test]
fn random_walks() {
    use rayon::prelude::*;
    std::panic::set_hook(Box::new(|_| {}));
    let from: u64 = std::env::var("WALK_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let play = |seed: u64| std::panic::catch_unwind(|| walk(seed)).unwrap_or((vec!["PANIC"], String::new()));
    let started = std::time::Instant::now();
    let rows: Vec<_> = (from + 1..=from + 3000).into_par_iter().filter(|_| started.elapsed().as_secs() < 900).map(|seed| (seed, play(seed), play(seed))).collect();
    println!("CASE sum {} walks from {from} | {:?}", rows.len(), started.elapsed());
    for r in rows.iter().filter(|r| !r.1.0.is_empty() || !r.2.0.is_empty()) { println!("CASE walk {} | {:?} / {:?} | {}", r.0, r.1.0, r.2.0, r.1.1); }
}

fn nested(m: &Mac, p: &ProfileId) {
    let window = open_win(&m.store, p, Some("https://front.example/"));
    let make = |url: &str, name: &str| {
        let tab = NewTab { url: Some(url.into()), ..NewTab::default() };
        let tab = m.store.dispatch(Action::NewTab { window: window.clone(), tab }).unwrap().tab.unwrap();
        let group = Action::GroupTabs { tabs: vec![tab], name: name.into(), pinned: true };
        m.store.dispatch(group).unwrap().group.unwrap()
    };
    let before = m.store.snapshot();
    let outer = make(PAGES[1], "Outer");
    let inner = make(PAGES[0], "Inner");
    m.store.dispatch(Action::MoveGroup { group: inner, before: None, pinned: true, parent: Some(outer) }).unwrap();
    m.engine.note_pin_choices(&before, &m.store.snapshot());
}

#[test]
fn nested_table() {
    for old_key in [false, true] { for who in [0, 1, 2] { for when in ["C is offline", "all are there"] { for restart in [false, true] {
        let folders = [tmp(), tmp()];
        let m: Vec<Mac> = (0..3).map(|n| mac(&format!("pc-{n}"))).collect();
        let p: Vec<ProfileId> = m.iter().map(|_| default_profile()).collect();
        let mut rig = Rig { folder: tmp(), m, p, away: vec![false; 3] };
        let joins = |rig: &Rig, first: usize, rest: &[usize], folder: &tempfile::TempDir| {
            let path = pstr(folder.path());
            rig.m[first].engine.turn_on(&path).unwrap();
            rig.m[first].cycles(2);
            for d in rest {
                rig.m[*d].engine.enter_phrase(&path, &rig.m[first].words()).unwrap();
                for _ in 0..6 { for m in std::iter::once(&first).chain(rest) { rig.m[*m].cycles(1); } }
            }
        };
        if old_key {
            nested(&rig.m[0], &rig.p[0]);
            nested(&rig.m[1], &rig.p[1]);
            open_win(&rig.m[2].store, &rig.p[2], Some("https://filler.example/"));
            joins(&rig, 1, &[2], &folders[0]);
            for d in [1, 2] { rig.m[d].engine.stop(false); }
        } else {
            nested(&rig.m[0], &rig.p[0]);
            for d in [1, 2] { open_win(&rig.m[d].store, &rig.p[d], Some("https://filler.example/")); }
        }
        joins(&rig, 0, &[1, 2], &folders[1]);
        rig.sync(4);
        let start = rig.verdict(&PAGES[..2], &[]);
        if when == "C is offline" { rig.away[if who == 2 { 1 } else { 2 }] = true; }
        let removed = rig.unpin(who, PAGES[0]);
        rig.sync(4);
        if restart { for d in 0..3 { rig.restart(d); } }
        rig.away = vec![false; 3];
        rig.sync(8);
        let first = rig.verdict(&PAGES[1..2], &PAGES[..1]);
        for d in 0..3 { rig.restart(d); }
        rig.sync(5);
        let have: Vec<_> = (0..3).map(|d| rig.held(d)).collect();
        println!("CASE nested old key {old_key}, removed on {who}, one computer away {}, restart {restart} | before {start:?} removed {removed} after {first:?} again {:?} | {have:?}", when == "C is offline", rig.verdict(&PAGES[1..2], &PAGES[..1]));
    } } } }
}

fn folders_on(m: &Mac, p: &ProfileId, pages: &[(&str, &str, Option<&str>)]) {
    let window = open_win(&m.store, p, Some("https://front.example/"));
    let before = m.store.snapshot();
    let mut made: std::collections::HashMap<&str, ardia_state::GroupId> = Default::default();
    for (url, name, parent) in pages {
        let tab = NewTab { url: Some((*url).into()), ..NewTab::default() };
        let tab = m.store.dispatch(Action::NewTab { window: window.clone(), tab }).unwrap().tab.unwrap();
        let group = Action::GroupTabs { tabs: vec![tab], name: (*name).into(), pinned: true };
        let group = m.store.dispatch(group).unwrap().group.unwrap();
        if let Some(parent) = parent {
            m.store.dispatch(Action::MoveGroup { group: group.clone(), before: None, pinned: true, parent: Some(made[parent].clone()) }).unwrap();
        }
        made.insert(name, group);
    }
    m.engine.note_pin_choices(&before, &m.store.snapshot());
}

fn folder_shape(rig: &Rig, d: usize) -> Vec<String> {
    let s = rig.m[d].store.snapshot();
    let mut out: Vec<String> = s.groups.values().filter(|g| g.pinned && g.profile_id == rig.p[d]).map(|g| {
        let mut path = vec![g.name.clone()];
        let mut at = g.parent_id.clone();
        while let Some(up) = at.and_then(|id| s.groups.get(&id)) { path.insert(0, up.name.clone()); at = up.parent_id.clone(); if path.len() > 9 { break; } }
        let mut own: Vec<&str> = g.tab_ids.iter().filter_map(|t| s.tabs.get(t)).filter(|t| s.group_of(t.id.as_str()).is_some_and(|inner| inner.id == g.id)).map(|t| t.pin_home()).collect();
        own.sort();
        format!("{}: {}", path.join(" > "), own.join(" "))
    }).collect();
    out.sort();
    out
}

fn joined_twice(pages: &[(&str, &str, Option<&str>)], old_key: bool, folders: &[tempfile::TempDir; 2]) -> Rig {
    let m: Vec<Mac> = (0..3).map(|n| mac(&format!("pc-{n}"))).collect();
    let p: Vec<ProfileId> = m.iter().map(|_| default_profile()).collect();
    let rig = Rig { folder: tmp(), m, p, away: vec![false; 3] };
    let joins = |first: usize, rest: &[usize], folder: &tempfile::TempDir| {
        let path = pstr(folder.path());
        rig.m[first].engine.turn_on(&path).unwrap();
        rig.m[first].cycles(2);
        for d in rest {
            rig.m[*d].engine.enter_phrase(&path, &rig.m[first].words()).unwrap();
            for _ in 0..6 { for m in std::iter::once(&first).chain(rest) { rig.m[*m].cycles(1); } }
        }
    };
    folders_on(&rig.m[0], &rig.p[0], pages);
    if old_key {
        folders_on(&rig.m[1], &rig.p[1], pages);
        open_win(&rig.m[2].store, &rig.p[2], Some("https://filler.example/"));
        joins(1, &[2], &folders[0]);
        for d in [1, 2] { rig.m[d].engine.stop(false); }
    } else {
        for d in [1, 2] { open_win(&rig.m[d].store, &rig.p[d], Some("https://filler.example/")); }
    }
    joins(0, &[1, 2], &folders[1]);
    rig.sync(4);
    rig
}

fn told(rig: &mut Rig, must: &[&str], gone: &[&str]) -> String {
    let all = |rig: &Rig| (0..3).map(|d| folder_shape(rig, d)).collect::<Vec<_>>();
    let same = |shapes: &[Vec<String>]| shapes.windows(2).all(|two| two[0] == two[1]);
    let (first, shapes) = (rig.verdict(must, gone), all(rig));
    let busy = rig.busy();
    for d in 0..3 { rig.restart(d); }
    rig.sync(5);
    let again = all(rig);
    format!("after {first:?}{}{} again {:?}{} | {again:?}", if same(&shapes) { "" } else { " FOLDERS DIFFER" }, if busy { " BUSY" } else { "" }, rig.verdict(must, gone), if same(&again) { "" } else { " FOLDERS DIFFER" })
}

#[test]
fn deep_table() {
    let deep = [(PAGES[1], "One", None), (PAGES[2], "Two", Some("One")), (PAGES[0], "Three", Some("Two"))];
    for old_key in [false, true] { for what in ["nothing", "the page at the bottom is removed", "the folder in the middle is renamed"] { for who in [0, 1, 2] {
        let folders = [tmp(), tmp()];
        let mut rig = joined_twice(&deep, old_key, &folders);
        let start = (0..3).map(|d| folder_shape(&rig, d)).collect::<Vec<_>>();
        rig.away[if who == 2 { 1 } else { 2 }] = true;
        let (mut must, mut gone) = (PAGES[..3].to_vec(), Vec::new());
        match what {
            "the page at the bottom is removed" => { assert!(rig.unpin(who, PAGES[0])); must.remove(0); gone.push(PAGES[0]); }
            "the folder in the middle is renamed" => {
                let group = rig.m[who].store.snapshot().groups.values().find(|g| g.pinned && g.name == "Two").expect("Two").id.clone();
                rig.must(who, Action::UpdateGroup { group, patch: ardia_state::actions::GroupPatch { name: Some("Middle".into()), ..Default::default() } });
            }
            _ => {}
        }
        rig.sync(4);
        rig.away = vec![false; 3];
        rig.sync(8);
        println!("CASE deep old key {old_key}, {what} on {who} | start {start:?} | {}", told(&mut rig, &must, &gone));
    } } }
}

#[test]
fn moved_folder_table() {
    let side_by_side = [(PAGES[1], "Outer", None), (PAGES[0], "Moved", None)];
    let inside = [(PAGES[1], "Outer", None), (PAGES[0], "Moved", Some("Outer"))];
    for old_key in [false, true] { for into in [true, false] { for who in [0, 1, 2] { for restart in [false, true] {
        let folders = [tmp(), tmp()];
        let mut rig = joined_twice(if into { &side_by_side } else { &inside }, old_key, &folders);
        let start = (0..3).map(|d| folder_shape(&rig, d)).collect::<Vec<_>>();
        let away = if who == 2 { 1 } else { 2 };
        rig.away[away] = true;
        let s = rig.m[who].store.snapshot();
        let named = |name: &str| s.groups.values().find(|g| g.pinned && g.name == name).expect(name).id.clone();
        rig.must(who, Action::MoveGroup { group: named("Moved"), before: None, pinned: true, parent: into.then(|| named("Outer")) });
        rig.sync(4);
        if restart { rig.restart(away); }
        rig.away = vec![false; 3];
        rig.sync(8);
        println!("CASE moved old key {old_key}, folder {} on {who}, {away} was away, restart {restart} | start {start:?} | {}", if into { "into Outer" } else { "out of Outer" }, told(&mut rig, &PAGES[..2], &[]));
    } } } }
}

fn comes_back_with_old_keys(pages: &[(&str, &str, Option<&str>)], change: &dyn Fn(&Rig), restart: bool, folders: &[tempfile::TempDir; 2]) -> (Rig, Vec<Vec<String>>) {
    let m: Vec<Mac> = (0..3).map(|n| mac(&format!("pc-{n}"))).collect();
    let p: Vec<ProfileId> = m.iter().map(|_| default_profile()).collect();
    let mut rig = Rig { folder: tmp(), m, p, away: vec![false; 3] };
    let joins = |rig: &Rig, d: usize, first: usize, there: &[usize], folder: &tempfile::TempDir| {
        rig.m[d].engine.enter_phrase(&pstr(folder.path()), &rig.m[first].words()).unwrap();
        for _ in 0..6 { for m in there { rig.m[*m].cycles(1); } }
    };
    for d in [0, 1] { folders_on(&rig.m[d], &rig.p[d], pages); }
    open_win(&rig.m[2].store, &rig.p[2], Some("https://filler.example/"));
    rig.m[1].engine.turn_on(&pstr(folders[0].path())).unwrap();
    rig.m[1].cycles(2);
    joins(&rig, 2, 1, &[2, 1], &folders[0]);
    for d in [1, 2] { rig.m[d].engine.stop(false); }
    rig.m[0].engine.turn_on(&pstr(folders[1].path())).unwrap();
    rig.m[0].cycles(2);
    joins(&rig, 1, 0, &[1, 0], &folders[1]);
    let start = (0..3).map(|d| folder_shape(&rig, d)).collect();
    change(&rig);
    for _ in 0..4 { for d in [0, 1] { rig.m[d].cycles(1); } }
    if restart { rig.restart(2); }
    joins(&rig, 2, 0, &[2, 1, 0], &folders[1]);
    rig.sync(4);
    (rig, start)
}

#[test]
fn back_with_old_keys_table() {
    let deep = [(PAGES[1], "One", None), (PAGES[2], "Two", Some("One")), (PAGES[0], "Three", Some("Two"))];
    let side_by_side = [(PAGES[1], "Outer", None), (PAGES[0], "Moved", None)];
    let inside = [(PAGES[1], "Outer", None), (PAGES[0], "Moved", Some("Outer"))];
    let named = |rig: &Rig, d: usize, name: &str| rig.m[d].store.snapshot().groups.values().find(|g| g.pinned && g.name == name).expect(name).id.clone();
    for what in ["nothing", "page three levels deep is removed", "middle folder is renamed", "folder is moved into Outer", "folder is moved out of Outer"] { for who in [0, 1] { for restart in [false, true] {
        let folders = [tmp(), tmp()];
        let change = |rig: &Rig| match what {
            "page three levels deep is removed" => assert!(rig.unpin(who, PAGES[0])),
            "middle folder is renamed" => rig.must(who, Action::UpdateGroup { group: named(rig, who, "Two"), patch: ardia_state::actions::GroupPatch { name: Some("Middle".into()), ..Default::default() } }),
            "folder is moved into Outer" => rig.must(who, Action::MoveGroup { group: named(rig, who, "Moved"), before: None, pinned: true, parent: Some(named(rig, who, "Outer")) }),
            "folder is moved out of Outer" => rig.must(who, Action::MoveGroup { group: named(rig, who, "Moved"), before: None, pinned: true, parent: None }),
            _ => {}
        };
        let pages: &[_] = match what { "folder is moved into Outer" => &side_by_side, "folder is moved out of Outer" => &inside, _ => &deep };
        let (mut rig, start) = comes_back_with_old_keys(pages, &change, restart, &folders);
        let removed = what.contains("removed");
        let must: Vec<&str> = pages.iter().map(|p| p.0).filter(|u| !removed || *u != PAGES[0]).collect();
        let gone: Vec<&str> = if removed { vec![PAGES[0]] } else { vec![] };
        println!("CASE back {what} on {who}, restart {restart} | {} | start {start:?}", told(&mut rig, &must, &gone));
    } } }
}

fn whole_shape(rig: &Rig, d: usize) -> Vec<String> {
    let s = rig.m[d].store.snapshot();
    let mut out = folder_shape(rig, d);
    let loose = s.tabs.values().filter(|t| t.profile_id == rig.p[d] && t.pin.is_some() && s.group_of(t.id.as_str()).is_none());
    out.extend(loose.map(|t| format!("- {}", t.pin_home())));
    out.sort();
    out
}

fn all_shapes(rig: &Rig) -> Vec<Vec<String>> {
    (0..3).map(|d| whole_shape(rig, d)).collect()
}

fn loose_pin(m: &Mac, p: &ProfileId, url: &str, pin: TabPin) {
    let window = open_win(&m.store, p, Some("https://front.example/"));
    let before = m.store.snapshot();
    let tab = NewTab { url: Some(url.into()), ..NewTab::default() };
    let tab = m.store.dispatch(Action::NewTab { window, tab }).unwrap().tab.unwrap();
    m.store.dispatch(Action::SetPin { tab: tab.clone(), pin: Some(pin) }).unwrap();
    if url.contains("newtab") { let _ = m.store.dispatch(Action::SetPinnedUrl { tab, url: Some(url.into()) }); }
    m.engine.note_pin_choices(&before, &m.store.snapshot());
}

fn reaches(rig: &Rig, b: usize, c: usize) -> String {
    let (on_b, on_c) = (rig.m[b].store.snapshot(), rig.m[c].store.snapshot());
    let members = crate::adapters::pinned::pinned_members(&on_c);
    let pins = on_c.tabs.values().filter(|t| t.pin.is_some() || members.contains(&t.id));
    let pins = pins.filter(|t| on_b.tabs.get(t.pin_key()).is_some_and(|held| held.pin_key() != t.pin_key())).count();
    let folders = on_c.groups.values().filter(|g| g.pinned);
    let folders = folders.filter(|g| on_b.groups.get(g.pin_key()).is_some_and(|held| held.pin_key() != g.pin_key())).count();
    format!("old keys in B's tabs: {pins} pins, {folders} folders")
}

#[test]
fn seven_table() {
    let pair = |list: &[&str]| -> Vec<String> { let mut v: Vec<String> = list.iter().map(|x| x.replace("p0", PAGES[0]).replace("p1", PAGES[1]).replace("p2", PAGES[2]).replace("p3", PAGES[3]).replace("NEW", MOVED)).collect(); v.sort(); v };
    let work = [(PAGES[1], "Work", None)];
    let with_inner = [(PAGES[1], "Work", None), (PAGES[2], "Inner", Some("Work"))];
    let beside = [(PAGES[3], "Outer", None), (PAGES[1], "Work", None)];
    let within = [(PAGES[3], "Outer", None), (PAGES[1], "Work", Some("Outer"))];
    type Pages = Vec<(&'static str, &'static str, Option<&'static str>)>;
    let cases: Vec<(&str, Pages, Vec<String>)> = vec![
        ("1 address, row", vec![], pair(&["- p0", "- NEW"])),
        ("1 address, Top App", vec![], pair(&["- p0", "- NEW"])),
        ("1 address, in a folder (AS ON MAIN, known)", work.to_vec(), pair(&["Work: p1"])),
        ("2 folder renamed, page in common", work.to_vec(), pair(&["Team: p1"])),
        ("3 folder renamed, page in common only inside", with_inner.to_vec(), pair(&["Team: NEW p1", "Team > Inner: p2"])),
        ("4 folder renamed, no page in common", work.to_vec(), pair(&["Team: NEW", "Work: p1"])),
        ("5 the same, A moved Work into Outer", beside.to_vec(), pair(&["Outer: p3", "Outer > Work: p1", "Team: NEW"])),
        ("5 the same, B moved Work into Outer", beside.to_vec(), pair(&["Outer: p3", "Outer > Work: p1", "Team: NEW"])),
        ("5 the same, A moved Work out of Outer", within.to_vec(), pair(&["Outer: p3", "Work: p1", "Outer > Team: NEW"])),
        ("5 the same, B moved Work out of Outer", within.to_vec(), pair(&["Outer: p3", "Work: p1", "Outer > Team: NEW"])),
        ("6 removed on C after joining, row", vec![], pair(&["- p0"])),
        ("6 removed on C after joining, Top App", vec![], pair(&["- p0"])),
        ("6 removed on C after joining, in a folder (AS ON MAIN, known)", work.to_vec(), pair(&["Work: p1"])),
        ("7 new tab page, row", vec![], vec![]),
        ("7 new tab page, Top App", vec![], vec![]),
    ];
    for (name, pages, want) in &cases { for c in 0..3 { for restart in [false, true] {
        let (a, b) = ((c + 1) % 3, (c + 2) % 3);
        let run = || {
            let m: Vec<Mac> = (0..3).map(|n| mac(&format!("pc-{n}"))).collect();
            let p: Vec<ProfileId> = m.iter().map(|_| default_profile()).collect();
            let mut rig = Rig { folder: tmp(), m, p, away: vec![false; 3] };
            let folders = [tmp(), tmp()];
            let blank = name.starts_with('7');
            let page = if blank { "ardia://newtab" } else { PAGES[0] };
            for d in [a, b] {
                if pages.is_empty() { loose_pin(&rig.m[d], &rig.p[d], page, if name.contains("Top App") { TabPin::TILE } else { TabPin::Row }); }
                else { folders_on(&rig.m[d], &rig.p[d], pages); }
            }
            open_win(&rig.m[c].store, &rig.p[c], Some("https://filler.example/"));
            let rounds = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
            rig.m[b].engine.turn_on(&pstr(folders[0].path())).unwrap();
            rig.m[b].cycles(2);
            rig.m[c].engine.enter_phrase(&pstr(folders[0].path()), &rig.m[b].words()).unwrap();
            rounds(&rig, 6, &[c, b]);
            for d in [b, c] { rig.m[d].engine.stop(false); }
            let came = whole_shape(&rig, c);
            let named = |rig: &Rig, d: usize, name: &str| rig.m[d].store.snapshot().groups.values().find(|g| g.pinned && g.name == name).expect(name).id.clone();
            let elsewhere = |rig: &Rig, from: &str, to: &str| { let tab = rig.find(c, from).expect("C has the pin"); rig.must(c, Action::SetPinnedUrl { tab, url: Some(to.into()) }); };
            match &name[..1] {
                "1" | "6" => elsewhere(&rig, if pages.is_empty() { PAGES[0] } else { PAGES[1] }, MOVED),
                "7" => elsewhere(&rig, "ardia://newtab", "chrome://newtab"),
                _ => {
                    let group = named(&rig, c, "Work");
                    rig.must(c, Action::UpdateGroup { group, patch: ardia_state::actions::GroupPatch { name: Some("Team".into()), ..Default::default() } });
                    if !name.starts_with('2') { elsewhere(&rig, PAGES[1], MOVED); }
                }
            }
            if restart { rig.restart(c); }
            rig.m[a].engine.turn_on(&pstr(folders[1].path())).unwrap();
            rig.m[a].cycles(2);
            rig.m[b].engine.enter_phrase(&pstr(folders[1].path()), &rig.m[a].words()).unwrap();
            rounds(&rig, 6, &[b, a]);
            if name.starts_with('5') {
                let who = if name.contains("A moved") { a } else { b };
                let parent = name.contains("into").then(|| named(&rig, who, "Outer"));
                rig.must(who, Action::MoveGroup { group: named(&rig, who, "Work"), before: None, pinned: true, parent });
                rounds(&rig, 4, &[a, b]);
            }
            let reached = reaches(&rig, b, c);
            let before = whole_shape(&rig, c);
            rig.m[c].engine.enter_phrase(&pstr(folders[1].path()), &rig.m[a].words()).unwrap();
            rounds(&rig, 6, &[c, b, a]);
            let mut note = "";
            if name.starts_with('6') { if !rig.unpin(c, MOVED) { note = ", C's changed page was gone already"; } rounds(&rig, 6, &[c, b, a]); }
            let first = all_shapes(&rig);
            for d in 0..3 { rig.restart(d); }
            rounds(&rig, 5, &[c, b, a]);
            let again = all_shapes(&rig);
            let right = |all: &[Vec<String>]| if blank { all.iter().all(|s| s.len() == 1) } else { all.iter().all(|s| s == want) };
            let alike = |all: &[Vec<String>]| all.windows(2).all(|two| two[0] == two[1]);
            format!("{}{note} | {reached} | alike {}, after a restart right {} alike {} | C got {came:?}, joined with {before:?} | A {:?} B {:?} C {:?}{}", if right(&first) { "RIGHT" } else { "WRONG" }, alike(&first), right(&again), alike(&again), first[a], first[b], first[c], if again == first { String::new() } else { format!(" | after a restart {again:?}") })
        };
        let row = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_or_else(|e| format!("PANIC {:?}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))));
        println!("CASE seven {name}, C is computer {c}, restart {restart} | {row}");
    } } }
}

fn once_each(all: Vec<Vec<String>>) -> Vec<Vec<String>> {
    all.into_iter().map(|mut one| { one.sort(); one.dedup(); one }).collect()
}

fn pins_at(rig: &Rig, d: usize, url: &str) -> usize {
    let s = rig.m[d].store.snapshot();
    let members = crate::adapters::pinned::pinned_members(&s);
    let pins = s.tabs.values().filter(|t| t.profile_id == rig.p[d] && t.pin_home() == url && (t.pin.is_some() || members.contains(&t.id)));
    pins.map(|t| t.pin_key().to_owned()).collect::<std::collections::HashSet<_>>().len()
}

#[test]
fn eight_table() {
    for c in 0..3 { for first in ["A", "C"] { for restart in [false, true] {
        let (a, b) = ((c + 1) % 3, (c + 2) % 3);
        let run = || {
            let m: Vec<Mac> = (0..3).map(|n| mac(&format!("pc-{n}"))).collect();
            let p: Vec<ProfileId> = m.iter().map(|_| default_profile()).collect();
            let mut rig = Rig { folder: tmp(), m, p, away: vec![false; 3] };
            let folders = [tmp(), tmp()];
            let rounds = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
            let named = |rig: &Rig, d: usize, name: &str| rig.m[d].store.snapshot().groups.values().find(|g| g.pinned && g.name == name).unwrap_or_else(|| panic!("{name} on {d}: {:?}", whole_shape(rig, d))).id.clone();
            for d in [a, b] { folders_on(&rig.m[d], &rig.p[d], &[(PAGES[1], "Work", None)]); }
            open_win(&rig.m[c].store, &rig.p[c], Some("https://filler.example/"));
            rig.m[b].engine.turn_on(&pstr(folders[0].path())).unwrap();
            rig.m[b].cycles(2);
            rig.m[c].engine.enter_phrase(&pstr(folders[0].path()), &rig.m[b].words()).unwrap();
            rounds(&rig, 6, &[c, b]);
            for d in [b, c] { rig.m[d].engine.stop(false); }
            let group = named(&rig, c, "Work");
            rig.must(c, Action::UpdateGroup { group, patch: ardia_state::actions::GroupPatch { name: Some("Team".into()), ..Default::default() } });
            let tab = rig.find(c, PAGES[1]).expect("C has the page");
            rig.must(c, Action::SetPinnedUrl { tab, url: Some(MOVED.into()) });
            rig.m[a].engine.turn_on(&pstr(folders[1].path())).unwrap();
            rig.m[a].cycles(2);
            rig.m[b].engine.enter_phrase(&pstr(folders[1].path()), &rig.m[a].words()).unwrap();
            rounds(&rig, 6, &[b, a]);
            rig.m[c].engine.enter_phrase(&pstr(folders[1].path()), &rig.m[a].words()).unwrap();
            rounds(&rig, 6, &[c, b, a]);
            let two = |rig: &Rig, d: usize| { let s = whole_shape(rig, d); s.iter().any(|x| x == &format!("Work: {}", PAGES[1])) && s.iter().any(|x| x.starts_with("Team: ") && x.contains(MOVED)) };
            if !(0..3).all(|d| two(&rig, d)) { return format!("NOT REACHED, not two folders after joining: {:?}", all_shapes(&rig)); }
            folders_on(&rig.m[a], &rig.p[a], &[(PAGES[3], "Outer", None), (PAGES[2], "Inner", Some("Outer"))]);
            let window = { let s = rig.m[a].store.snapshot(); s.groups[&named(&rig, a, "Outer")].window_id.clone() };
            let tab = NewTab { url: Some(PAGES[1].into()), background: true, ..NewTab::default() };
            let twin = rig.m[a].store.dispatch(Action::NewTab { window, tab }).unwrap().tab.unwrap();
            rig.must(a, Action::DropIntoGroup { group: named(&rig, a, "Outer"), tabs: vec![twin] });
            let dropped = whole_shape(&rig, a);
            rounds(&rig, 6, &[a, b, c]);
            let start = once_each(all_shapes(&rig));
            let s = rig.m[a].store.snapshot();
            let outer = named(&rig, a, "Outer");
            let twin = s.groups[&outer].tab_ids.iter().find(|t| s.tabs[*t].pin_home() == PAGES[1]).cloned();
            let Some(twin) = twin else { return format!("NOT REACHED, the same page isn't in Outer: right after dropping {dropped:?} | after syncing {start:?}"); };
            rig.must(a, Action::DropIntoGroup { group: named(&rig, a, "Inner"), tabs: vec![twin] });
            rig.must(c, Action::MoveGroup { group: named(&rig, c, "Inner"), before: None, pinned: true, parent: Some(named(&rig, c, "Team")) });
            let moved = once_each(vec![whole_shape(&rig, a), whole_shape(&rig, c)]);
            let order = if first == "A" { [a, c, b] } else { [c, a, b] };
            if restart { for d in [a, c] { rig.restart(d); } }
            rounds(&rig, 8, &order);
            let after = once_each(all_shapes(&rig));
            for d in 0..3 { rig.restart(d); }
            rounds(&rig, 5, &order);
            let again = once_each(all_shapes(&rig));
            let whole = |rig: &Rig| (0..3).all(|d| [(MOVED, 1), (PAGES[1], 2), (PAGES[2], 1), (PAGES[3], 1)].iter().all(|(url, n)| pins_at(rig, d, url) == *n));
            let right = (0..3).all(|d| two(&rig, d)) && whole(&rig);
            format!("{} | nothing lost or doubled {} | alike {} | start {:?} | A moved it to {:?} | C moved it to {:?} | after {after:?}{}", if right { "RIGHT" } else { "WRONG" }, whole(&rig), again.windows(2).all(|x| x[0] == x[1]), start[0], moved[0], moved[1], if again == after { String::new() } else { format!(" | after a restart {again:?}") })
        };
        let row = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_or_else(|e| format!("PANIC {:?}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))));
        println!("CASE eight same page in an inner folder, its outer folder changed, C is computer {c}, {first} syncs first, restart {restart} | {row}");
    } } }
}

fn joined_pair(pages: &[(&str, &str, Option<&str>)], c: usize, folders: &[tempfile::TempDir; 2]) -> Rig {
    let (a, b) = ((c + 1) % 3, (c + 2) % 3);
    let m: Vec<Mac> = (0..3).map(|n| mac(&format!("pc-{n}"))).collect();
    let p: Vec<ProfileId> = m.iter().map(|_| default_profile()).collect();
    let rig = Rig { folder: tmp(), m, p, away: vec![false; 3] };
    for d in [a, b] { folders_on(&rig.m[d], &rig.p[d], pages); }
    open_win(&rig.m[c].store, &rig.p[c], Some("https://filler.example/"));
    rig.m[b].engine.turn_on(&pstr(folders[0].path())).unwrap();
    rig.m[b].cycles(2);
    rig.m[c].engine.enter_phrase(&pstr(folders[0].path()), &rig.m[b].words()).unwrap();
    turns(&rig, 6, &[c, b]);
    for d in [b, c] { rig.m[d].engine.stop(false); }
    rig.m[a].engine.turn_on(&pstr(folders[1].path())).unwrap();
    rig.m[a].cycles(2);
    rig.m[b].engine.enter_phrase(&pstr(folders[1].path()), &rig.m[a].words()).unwrap();
    turns(&rig, 6, &[b, a]);
    rig
}

fn turns(rig: &Rig, n: usize, there: &[usize]) {
    for _ in 0..n { for d in there { rig.m[*d].cycles(1); } }
}

fn folder_id(rig: &Rig, d: usize, name: &str) -> ardia_state::GroupId {
    let s = rig.m[d].store.snapshot();
    s.groups.values().find(|g| g.pinned && g.name == name).unwrap_or_else(|| panic!("no {name} on {d}: {:?}", whole_shape(rig, d))).id.clone()
}

fn name_it(rig: &Rig, d: usize, from: &str, to: &str) {
    let patch = ardia_state::actions::GroupPatch { name: Some(to.into()), ..Default::default() };
    rig.must(d, Action::UpdateGroup { group: folder_id(rig, d, from), patch });
}

fn holds(rig: &Rig, url: &str) -> bool {
    (0..3).all(|d| rig.held(d).get(url) == Some(&1))
}

fn catching(run: impl FnOnce() -> String) -> String {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_or_else(|e| format!("STOPPED {:?}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))))
}

#[test]
fn nine_table() {
    let pages = [(PAGES[3], "Outer", None), (PAGES[1], "Work", None)];
    let tidy = |all: Vec<Vec<String>>| format!("{all:?}");
    for c in 0..3 { for restart in [false, true] {
        let (a, b) = ((c + 1) % 3, (c + 2) % 3);
        for c_name in ["Work", "Named", "Team"] {
            let row = catching(|| {
                let folders = [tmp(), tmp()];
                let mut rig = joined_pair(&pages, c, &folders);
                let tab = rig.find(c, PAGES[1]).expect("C has the page");
                rig.must(c, Action::SetPinnedUrl { tab, url: Some(MOVED.into()) });
                if c_name != "Work" { name_it(&rig, c, "Work", c_name); }
                rig.must(a, Action::MoveGroup { group: folder_id(&rig, a, "Work"), before: None, pinned: true, parent: Some(folder_id(&rig, a, "Outer")) });
                turns(&rig, 2, &[a]);
                name_it(&rig, b, "Work", "Named");
                turns(&rig, 6, &[b, a]);
                let shown = whole_shape(&rig, a);
                let sync_name = shown.iter().find(|x| x.contains(PAGES[1])).and_then(|x| x.split(": ").next()).and_then(|x| x.rsplit(" > ").next()).unwrap_or("?").to_owned();
                if restart { rig.restart(c); }
                let reached = reaches(&rig, b, c);
                rig.m[c].engine.enter_phrase(&pstr(folders[1].path()), &rig.m[a].words()).unwrap();
                turns(&rig, 6, &[c, b, a]);
                for d in 0..3 { rig.restart(d); }
                turns(&rig, 5, &[c, b, a]);
                let all = all_shapes(&rig);
                let alike = all.windows(2).all(|x| x[0] == x[1]);
                let both = holds(&rig, PAGES[1]) && holds(&rig, MOVED) && holds(&rig, PAGES[3]);
                let apart = sync_name != c_name;
                let right = alike && (if apart { both } else { true });
                format!("{} | {reached} | sync shows {sync_name}, C calls it {c_name}, so {} | both pages everywhere {both}, alike {alike} | before joining {shown:?} | {}", if right { "RIGHT" } else { "WRONG" }, if apart { "two folders" } else { "one folder, as on main" }, tidy(all))
            });
            println!("CASE seven 9a two records before joining, C calls it {c_name}, C is computer {c}, restart {restart} | {row}");
        }
        for late_name in ["Work", "Other"] {
            let row = catching(|| {
                let folders = [tmp(), tmp()];
                let mut rig = joined_pair(&pages, c, &folders);
                let tab = rig.find(c, PAGES[1]).expect("C has the page");
                rig.must(c, Action::SetPinnedUrl { tab, url: Some(MOVED.into()) });
                name_it(&rig, c, "Work", "Team");
                let reached = reaches(&rig, b, c);
                rig.m[c].engine.enter_phrase(&pstr(folders[1].path()), &rig.m[a].words()).unwrap();
                turns(&rig, 6, &[c, b, a]);
                if !(holds(&rig, PAGES[1]) && holds(&rig, MOVED)) { return format!("NOT REACHED, not two folders after joining: {}", tidy(all_shapes(&rig))); }
                rig.must(a, Action::MoveGroup { group: folder_id(&rig, a, "Team"), before: None, pinned: true, parent: Some(folder_id(&rig, a, "Outer")) });
                name_it(&rig, c, "Team", late_name);
                if restart { rig.restart(c); }
                turns(&rig, 2, &[a]);
                turns(&rig, 8, &[c, b, a]);
                for d in 0..3 { rig.restart(d); }
                turns(&rig, 5, &[c, b, a]);
                let all = all_shapes(&rig);
                let alike = all.windows(2).all(|x| x[0] == x[1]);
                let both = holds(&rig, PAGES[1]) && holds(&rig, MOVED) && holds(&rig, PAGES[3]);
                let named = |d: usize, url: &str| all[d].iter().find(|x| x.contains(url)).cloned().unwrap_or_default();
                format!("{} | {reached} | both pages everywhere {both}, alike {alike} | on A: {} and {} | on B: {} and {} | {}", if alike && both { "RIGHT" } else { "WRONG" }, named(a, PAGES[1]), named(a, MOVED), named(b, PAGES[1]), named(b, MOVED), tidy(all.clone()))
            });
            println!("CASE seven 9b two records after joining, C names it {late_name}, C is computer {c}, restart {restart} | {row}");
        }
        for (how, c_renames) in [("row", false), ("row", true), ("Top App", false), ("Top App", true)] {
            let row = catching(|| {
                let folders = [tmp(), tmp()];
                let mut rig = joined_pair(&[(PAGES[1], "Work", None)], c, &folders);
                let tab = rig.find(c, PAGES[1]).expect("C has the page");
                rig.must(c, Action::SetPinnedUrl { tab, url: Some(MOVED.into()) });
                if c_renames { name_it(&rig, c, "Work", "Team"); }
                let tab = rig.find(a, PAGES[1]).expect("A has the page");
                rig.must(a, Action::RemoveFromGroups { tabs: vec![tab.clone()] });
                rig.must(a, Action::SetPin { tab, pin: Some(if how == "row" { TabPin::Row } else { TabPin::TILE }) });
                turns(&rig, 6, &[a, b]);
                let shown = whole_shape(&rig, b);
                if shown != [format!("- {}", PAGES[1])] { return format!("NOT REACHED, B shows {shown:?}"); }
                if restart { rig.restart(c); }
                let reached = reaches(&rig, b, c);
                rig.m[c].engine.enter_phrase(&pstr(folders[1].path()), &rig.m[a].words()).unwrap();
                turns(&rig, 6, &[c, b, a]);
                for d in 0..3 { rig.restart(d); }
                turns(&rig, 5, &[c, b, a]);
                let all = all_shapes(&rig);
                let alike = all.windows(2).all(|x| x[0] == x[1]);
                let both = holds(&rig, PAGES[1]) && holds(&rig, MOVED);
                format!("{} | {reached} | both pages everywhere {both}, alike {alike} | {}", if alike && both { "RIGHT" } else { "WRONG" }, tidy(all))
            });
            println!("CASE seven 9c the folder was removed, its page is a {how}, C renamed the folder {c_renames}, C is computer {c}, restart {restart} | {row}");
        }
    } }
}

thread_local! { pub(crate) static REACHED: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) }; }

pub(crate) fn decided(folder: bool, other: bool) -> bool {
    if other { REACHED.with(|r| { let (pins, folders) = r.get(); r.set(if folder { (pins, folders + 1) } else { (pins + 1, folders) }); }); }
    other
}

const SPOTS: [&str; 8] = ["https://p0.example/", "https://p1.example/", "https://p2.example/", "https://p3.example/", "https://p4.example/", "https://moved.example/", "https://moved2.example/", "https://moved3.example/"];
const CODES: [&str; 8] = ["0", "1", "2", "3", "4", "A", "B", "C"];
const DRAWN: [usize; 8] = [0, 1, 2, 5, 6, 0, 1, 5];

#[derive(Clone, Copy)]
struct Step { op: usize, d: usize, u: usize, k: usize, n: usize }

struct Start { joins_last: bool, kind: usize, pins: usize, hidden: [bool; 3], share: bool, both: bool }

fn drawn(seed: u64) -> (Start, Vec<Step>) {
    let mut r = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..6 { r.n(2); }
    let start = Start { joins_last: seed % 2 == 1, kind: r.n(3), pins: 1 + r.n(2), hidden: [r.n(3) == 0, r.n(2) == 0, r.n(2) == 0], share: r.n(4) == 0, both: r.n(3) == 0 };
    let long = if start.joins_last { 24 } else { 8 + r.n(17) };
    let steps = (0..long).map(|_| Step { op: r.n(22), d: r.n(3), u: DRAWN[r.n(8)], k: r.n(3), n: r.n(3) }).collect();
    (start, steps)
}

fn code(url: &str) -> String {
    SPOTS.iter().position(|spot| *spot == url).map_or_else(|| format!("?{url}"), |n| CODES[n].to_owned())
}

struct Look { order: Vec<String>, folders: Vec<String>, keys: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> }

fn look(rig: &Rig, d: usize) -> Look {
    let s = rig.m[d].store.snapshot();
    let members = crate::adapters::pinned::pinned_members(&s);
    let mut keys: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> = Default::default();
    for t in s.tabs.values().filter(|t| t.profile_id == rig.p[d] && (t.pin.is_some() || members.contains(&t.id))) {
        keys.entry(code(t.pin_home())).or_default().insert(t.pin_key().to_owned());
    }
    for t in s.persisted.parked_pins.get(&rig.p[d]).into_iter().flat_map(|k| &k.tabs) {
        let home = t.snapshot.pinned_url.clone().unwrap_or_else(|| t.snapshot.url.clone());
        keys.entry(code(&home)).or_default().insert(t.id.clone());
    }
    let mut order = Vec::new();
    let windows = rig.windows(d);
    for id in windows.first().and_then(|w| s.windows.get(w)).into_iter().flat_map(|w| w.tab_ids.iter()) {
        let Some(t) = s.tabs.get(id) else { continue };
        if t.pin.is_none() && !members.contains(id) { continue; }
        order.push(match (s.group_of(id.as_str()), &t.pin) {
            (Some(g), _) => format!("{}/{}", g.name, code(t.pin_home())),
            (None, Some(TabPin::Row)) => format!("-{}", code(t.pin_home())),
            _ => format!("+{}", code(t.pin_home())),
        });
    }
    let mut folders: Vec<String> = s.groups.values().filter(|g| g.pinned && g.profile_id == rig.p[d]).map(|g| {
        let up = g.parent_id.as_ref().and_then(|id| s.groups.get(id)).map_or(String::new(), |up| format!("{}>", up.name));
        format!("{up}{}", g.name)
    }).collect();
    folders.sort();
    Look { order, folders, keys }
}

fn told_look(l: &Look) -> String {
    let keys: Vec<String> = l.keys.iter().map(|(page, k)| if k.len() > 1 { format!("{page}x{}", k.len()) } else { page.clone() }).collect();
    format!("{} # {} # {}", keys.join(","), l.order.join(","), l.folders.join(","))
}

struct Played { line: String, steps: String, wanted: std::collections::BTreeSet<usize>, looks: Vec<Look>, reached: (usize, usize) }

fn grouped(rig: &Rig, d: usize, page: usize, name: &str) {
    let window = rig.windows(d)[0].clone();
    let tab = NewTab { url: Some(SPOTS[page].into()), ..NewTab::default() };
    let tab = rig.m[d].store.dispatch(Action::NewTab { window, tab }).unwrap().tab.unwrap();
    rig.must(d, Action::GroupTabs { tabs: vec![tab], name: name.into(), pinned: true });
}

fn renamed(rig: &Rig, d: usize, page: usize, name: &str) -> bool {
    let Some(tab) = rig.find(d, SPOTS[page]) else { return false };
    let Some(group) = rig.m[d].store.snapshot().group_of(tab.as_str()).map(|g| g.id.clone()) else { return false };
    rig.act(d, Action::UpdateGroup { group, patch: ardia_state::actions::GroupPatch { name: Some(name.into()), ..Default::default() } });
    true
}

fn moved_to(rig: &Rig, d: usize, from: usize, to: usize) -> bool {
    if rig.find(d, SPOTS[to]).is_some() { return false; }
    let Some(tab) = rig.find(d, SPOTS[from]) else { return false };
    rig.act(d, Action::SetPinnedUrl { tab, url: Some(SPOTS[to].into()) });
    rig.find(d, SPOTS[from]).is_none() && rig.find(d, SPOTS[to]).is_some()
}

fn last_to_join(start: &Start) -> (Rig, tempfile::TempDir) {
    let m: Vec<Mac> = (0..3).map(|n| mac(&format!("pc-{n}"))).collect();
    let p: Vec<ProfileId> = m.iter().map(|_| default_profile()).collect();
    let (rig, first) = (Rig { folder: tmp(), m, p, away: vec![false; 3] }, tmp());
    for d in 0..3 {
        let side = create_profile(&rig.m[d].store, "Side");
        open_win(&rig.m[d].store, &side, Some("https://filler.example/"));
        rig.show(d);
    }
    for d in [0, 1] {
        rig.pin(d, SPOTS[0], ["Top App", "row"][start.kind % 2]);
        grouped(&rig, d, 1, "Work");
    }
    let turns = |n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    rig.m[1].engine.turn_on(&pstr(first.path())).unwrap();
    rig.m[1].cycles(2);
    rig.m[2].engine.enter_phrase(&pstr(first.path()), &rig.m[1].words()).unwrap();
    turns(6, &[2, 1]);
    for d in [1, 2] { rig.m[d].engine.stop(false); }
    assert!(moved_to(&rig, 2, 0, 5), "C changes the address");
    assert!(renamed(&rig, 2, 1, "Team"), "C renames the folder");
    if start.both { assert!(moved_to(&rig, 2, 1, 6), "C changes the other address"); }
    rig.m[0].engine.turn_on(&pstr(rig.folder.path())).unwrap();
    rig.m[0].cycles(2);
    rig.m[1].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[0].words()).unwrap();
    turns(6, &[1, 0]);
    rig.m[2].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[0].words()).unwrap();
    turns(2, &[2, 1, 0]);
    (rig, first)
}

fn play(seed: u64, keep: Option<&[usize]>) -> Played {
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    REACHED.with(|r| r.set((0, 0)));
    let (start, steps) = drawn(seed);
    let kinds = ["Top App", "row", "folder"];
    let (mut rig, _first) = if start.joins_last { last_to_join(&start) } else { (Rig::new(kinds[start.kind], start.pins, &start.hidden, start.share), tmp()) };
    let at_start = REACHED.with(|r| r.get());
    let (path, words) = (pstr(rig.folder.path()), rig.m[0].words());
    let mut wanted: std::collections::BTreeSet<usize> = if start.joins_last { [0, 1, 5].into() } else { (0..start.pins).collect() };
    if start.joins_last && start.both { wanted.insert(6); }
    let (mut touched, mut unclear) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    let (mut last, mut waiting): (std::collections::BTreeMap<usize, bool>, Vec<(usize, usize)>) = Default::default();
    let mut there = [true; 3];
    let mut log = Vec::new();
    let turns = |rig: &Rig, there: &[bool; 3], n: usize| for _ in 0..n { for d in 0..3 { if there[d] && !rig.away[d] { rig.m[d].cycles(1); } } };
    for (i, s) in steps.iter().enumerate() {
        if keep.is_some_and(|keep| !keep.contains(&i)) { continue; }
        let (d, u, url) = (s.d, s.u, SPOTS[s.u]);
        let mut changed = Vec::new();
        let did = match s.op {
            0 | 1 => rig.find(d, url).is_some().then(|| {
                for _ in 0..8 {
                    let Some(tab) = rig.find(d, url) else { break };
                    let member = rig.m[d].store.snapshot().group_of(tab.as_str()).is_some();
                    rig.act(d, if member { Action::RemoveFromGroups { tabs: vec![tab] } } else { Action::SetPin { tab, pin: None } });
                }
                touched.insert(u); last.insert(u, false); wanted.remove(&u); changed.push(u);
                format!("unpin{d}({})", CODES[u])
            }),
            2..=4 => rig.pin(d, url, kinds[s.k]).then(|| { last.insert(u, true); wanted.insert(u); changed.push(u); format!("pin{d}({} {})", CODES[u], kinds[s.k]) }),
            5 => rig.find(d, url).map(|tab| { rig.act(d, Action::RenameTab { tab, title: Some(format!("n{}", s.n)) }); format!("title{d}({})", CODES[u]) }),
            6 => rig.find(d, url).map(|tab| { rig.act(d, Action::GroupTabs { tabs: vec![tab], name: "Made".into(), pinned: true }); format!("group{d}({})", CODES[u]) }),
            7 => renamed(&rig, d, u, &format!("T{}", s.n)).then(|| format!("rename{d}({} T{})", CODES[u], s.n)),
            8 | 9 => { let to = 5 + s.n; (to != u && moved_to(&rig, d, u, to)).then(|| {
                touched.insert(u); last.insert(u, false); last.insert(to, true); wanted.remove(&u); wanted.insert(to); unclear.insert(u); changed.push(u); changed.push(to);
                format!("address{d}({}->{})", CODES[u], CODES[to])
            }) }
            10 => (!rig.windows(d).is_empty()).then(|| { rig.hide(d); format!("hide{d}") }),
            11 => rig.windows(d).is_empty().then(|| { rig.show(d); format!("show{d}") }),
            12 => { rig.away[d] = !rig.away[d]; Some(format!("{}{d}", if rig.away[d] { "offline" } else { "online" })) }
            13 => { rig.restart(d); Some(format!("restart{d}")) }
            14 | 15 => (there[d] && !rig.away[d] && there.iter().filter(|x| **x).count() > 1).then(|| {
                rig.m[d].engine.stop(false); there[d] = false;
                unclear.extend(waiting.iter().map(|(_, u)| *u));
                format!("leave{d}")
            }),
            16 | 17 => (!there[d] && !rig.away[d]).then(|| {
                let joined = rig.m[d].engine.enter_phrase(&path, &words).is_ok(); there[d] = joined;
                format!("rejoin{d}{}", if joined { "" } else { " REFUSED" })
            }),
            _ => { turns(&rig, &there, 1 + s.n); if s.n > 0 && there == [true; 3] && !rig.away.contains(&true) { waiting.clear(); } Some(format!("sync{}", 1 + s.n)) }
        };
        for u in changed {
            if there != [true; 3] || waiting.iter().any(|(by, page)| *by != d && *page == u) { unclear.insert(u); }
            waiting.push((d, u));
        }
        if let Some(did) = did { log.push(format!("{i}.{did}")); }
    }
    rig.away = vec![false; 3];
    let mut refused = 0;
    for d in 0..3 { if !there[d] { if rig.m[d].engine.enter_phrase(&path, &words).is_err() { refused += 1; } there[d] = true; } }
    turns(&rig, &there, 4);
    for d in 0..3 { rig.show(d); }
    turns(&rig, &there, 8);
    let told = |rig: &Rig| (0..3).map(|d| told_look(&look(rig, d))).collect::<Vec<_>>().join(" / ");
    let first = told(&rig);
    turns(&rig, &there, 12);
    let (second, looks) = (told(&rig), (0..3).map(|d| look(&rig, d)).collect::<Vec<_>>());
    for d in 0..3 { rig.restart(d); }
    turns(&rig, &there, 5);
    let third = told(&rig);
    let codes = |set: &std::collections::BTreeSet<usize>| set.iter().map(|u| CODES[*u]).collect::<Vec<_>>().join(",");
    let must = wanted.iter().copied().filter(|u| !touched.contains(u)).collect();
    let gone = last.iter().filter(|(u, on)| !**on && !unclear.contains(*u)).map(|(u, _)| *u).collect();
    let reached = REACHED.with(|r| r.get());
    let or_same = |now: &str, before: &str| if now == before { "same".to_owned() } else { now.to_owned() };
    let line = format!("start {} | reached {} {} later {} {} | refused {refused} | must {} | gone {} | wanted {} | A {first} | B {} | C {}", if start.joins_last { "17529" } else { "mine" }, reached.0, reached.1, reached.0 - at_start.0, reached.1 - at_start.1, codes(&must), codes(&gone), codes(&wanted), or_same(&second, &first), or_same(&third, &second));
    Played { line, steps: log.join(" "), wanted, looks, reached }
}

fn tried(seed: u64, keep: Option<&[usize]>) -> Option<Played> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| play(seed, keep))).ok()
}

#[test]
fn leaving_walks() {
    use rayon::prelude::*;
    let from: u64 = std::env::var("WALK_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let count: u64 = std::env::var("WALK_COUNT").ok().and_then(|v| v.parse().ok()).unwrap_or(3000);
    let started = std::time::Instant::now();
    let rows: Vec<_> = (from + 1..=from + count).into_par_iter().filter(|_| started.elapsed().as_secs() < 850).map(|seed| (seed, tried(seed, None), tried(seed, None))).collect();
    println!("CASE sum {} sequences from {from} | {:?}", rows.len(), started.elapsed());
    for (seed, one, two) in &rows {
        let (Some(one), Some(two)) = (one, two) else { println!("CASE leave {seed} PANIC {} {}", one.is_none(), two.is_none()); continue };
        println!("CASE leave {seed} 1 | {} | steps {}", one.line, one.steps);
        if two.line != one.line { println!("CASE leave {seed} 2 | {}", two.line); }
    }
}

#[test]
fn leaving_again() {
    for one in std::env::var("KEEP").unwrap_or_default().split_whitespace() {
        let (seed, keep) = one.split_once(':').unwrap();
        let keep: Vec<usize> = keep.split('.').filter_map(|n| n.parse().ok()).collect();
        for n in 1..=2 { match tried(seed.parse().unwrap(), Some(&keep)) {
            Some(p) => println!("CASE again {seed} {n} | {} | steps {}", p.line, p.steps),
            None => println!("CASE again {seed} {n} PANIC"),
        } }
    }
}

#[test]
fn leaving_shortest() {
    use rayon::prelude::*;
    let list = std::env::var("SHRINK").unwrap_or_default();
    let list: Vec<&str> = list.split_whitespace().collect();
    list.into_par_iter().for_each(|one| {
        let (seed, what) = one.split_once(':').unwrap();
        let seed: u64 = seed.parse().unwrap();
        let wrong = |keep: &[usize]| (0..2).all(|_| tried(seed, Some(keep)).is_some_and(|p| {
            if what == "folders" { return p.looks.windows(2).any(|two| two[0].folders.len() != two[1].folders.len()); }
            let page = CODES.iter().position(|c| *c == what).unwrap();
            p.wanted.contains(&page) && p.looks.iter().any(|l| !l.keys.contains_key(what))
        }));
        let mut keep: Vec<usize> = (0..drawn(seed).1.len()).collect();
        if !wrong(&keep) { println!("CASE short {one} | not wrong twice"); return; }
        let mut size = keep.len() / 2;
        while size > 0 {
            let (mut at, mut cut) = (0, false);
            while at < keep.len() {
                let mut fewer = keep.clone();
                fewer.drain(at..(at + size).min(keep.len()));
                if wrong(&fewer) { keep = fewer; cut = true; } else { at += size; }
            }
            if !(cut && size == 1) { size /= 2; }
        }
        let p = tried(seed, Some(&keep)).unwrap();
        println!("CASE short {one} | keep {seed}:{} | {} | steps {}", keep.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("."), p.line, p.steps);
    });
}

#[derive(Clone, Copy, Debug)]
struct Way { old: bool, settled: usize, maker: usize, page: usize, new: bool, second: usize, rounds: usize, address: usize, who: usize }

const SECOND: [&str; 4] = ["nothing", "C changes page 0", "C changes page 1", "C retitles page A"];
const ADDRESS: [&str; 4] = ["none", "of page A", "of page 0", "of page 1"];

impl Way {
    fn told(&self) -> String {
        let who = |d: usize| ["A", "B", "C"][d];
        format!("{} | {} rounds after joining | {} puts page {} into {} | {}, {} rounds | address {} | {}", if self.old { "old keys" } else { "plain start" }, self.settled, who(self.maker), CODES[self.page], if self.new { "a NEW folder" } else { "the folder of page 1" }, SECOND[self.second], self.rounds, ADDRESS[self.address], if self.who < 3 { format!("{} leaves and rejoins", who(self.who)) } else { "nobody leaves".into() })
    }
    fn steps(&self) -> usize {
        usize::from(self.old) + usize::from(self.second > 0) + usize::from(self.address > 0) + usize::from(self.who < 3) + usize::from(self.rounds > 0)
    }
}

fn plain_start() -> Rig {
    let m: Vec<Mac> = (0..3).map(|n| mac(&format!("pc-{n}"))).collect();
    let p: Vec<ProfileId> = m.iter().map(|_| default_profile()).collect();
    let rig = Rig { folder: tmp(), m, p, away: vec![false; 3] };
    for d in 0..3 {
        let side = create_profile(&rig.m[d].store, "Side");
        open_win(&rig.m[d].store, &side, Some("https://filler.example/"));
        rig.show(d);
    }
    rig.pin(0, SPOTS[0], "row");
    rig.pin(0, SPOTS[5], "row");
    grouped(&rig, 0, 1, "Work");
    let path = pstr(rig.folder.path());
    rig.m[0].engine.turn_on(&path).unwrap();
    rig.m[0].cycles(2);
    for d in [1, 2] { rig.m[d].engine.enter_phrase(&path, &rig.m[0].words()).unwrap(); rig.sync(1); }
    rig
}

fn shared(rig: &Rig, real: i64) -> String {
    let mut names: Vec<String> = Vec::new();
    let mut short = |key: &str| -> String {
        let at = names.iter().position(|n| n == key).unwrap_or_else(|| { names.push(key.to_owned()); names.len() - 1 });
        format!("k{at}")
    };
    let devices: Vec<Option<String>> = rig.m.iter().map(|m| m.engine.doc.lock().device_id.clone()).collect();
    let by = |h: &str| devices.iter().position(|d| d.as_ref().is_some_and(|d| h.ends_with(d.as_str()))).map_or("before", |d| ["A", "B", "C"][d]);
    let mut out = Vec::new();
    let mut earlier: Option<Vec<String>> = None;
    for d in 0..3 {
        let inner = rig.m[d].engine.inner.lock();
        let mut rows = Vec::new();
        for (_, scope) in &inner.scopes {
            for (k, r) in &scope.records {
                let folder = k.strip_prefix("pin:g:").map(|key| ("folder", key)).or_else(|| k.strip_prefix("pinn:g:").map(|key| ("inner folder", key)));
                let page = k.strip_prefix("pin:t:").map(|key| ("page", key)).or_else(|| k.strip_prefix("pinn:t:").map(|key| ("page inside", key)));
                let Some((what, key)) = folder.or(page) else { continue };
                let stamp = format!("{} at {}", by(&r.h), ardia_sync_merge_wall(&r.h) - real);
                let field = |name: &str| r.v.get(name).and_then(|v| v.as_str()).map(str::to_owned);
                let waits = if scope.unapplied.contains(k) { ", NOT APPLIED" } else { "" };
                let known = if scope.base.contains_key(k) { "" } else { ", no base" };
                rows.push(if r.v.is_null() { format!("{what} {} REMOVED by {stamp}{waits}{known}", short(key)) }
                    else if folder.is_some() { format!("{what} {} \"{}\"{} by {stamp}{waits}{known}", short(key), field("n").unwrap_or_default(), field("p").map_or(String::new(), |p| format!(" inside {}", short(&p)))) }
                    else { format!("{what} {} {} in {} by {stamp}{waits}{known}", short(key), field("u").map_or(String::new(), |u| code(&u)), field("g").map_or("no folder".into(), |g| short(&g))) });
            }
        }
        rows.sort();
        out.push(if earlier.as_ref() == Some(&rows) { "the same".into() } else { rows.join("; ") });
        if earlier.is_none() { earlier = Some(rows); }
    }
    for d in 0..3 {
        let s = rig.m[d].store.snapshot();
        let folders: Vec<String> = s.groups.values().filter(|g| g.pinned && g.profile_id == rig.p[d]).map(|g| format!("{} {}", short(g.pin_key()), g.name)).collect();
        let pages: Vec<String> = s.tabs.values().filter(|t| t.profile_id == rig.p[d] && rig.find(d, t.pin_home()).is_some() && t.pin_key.is_some() | t.pin.is_some()).map(|t| format!("{} {}{}{}", short(t.pin_key()), code(t.pin_home()), if t.pin.is_some() { " LOOSE" } else { "" }, s.group_of(t.id.as_str()).map_or(String::new(), |g| format!(" in {}", short(g.pin_key()))))).collect();
        let mut kept: Vec<String> = crate::adapters::pinned::choices(&s, &rig.p[d]).iter().filter_map(|(k, v)| { let (what, key) = k.split_once(':')?; Some(format!("{what} {} at {}", short(key), ardia_sync_merge_wall(v.as_str()?) - real)) }).collect();
        kept.sort();
        let waits: Vec<String> = crate::adapters::pinned::pin_sync(&s, &rig.p[d]).iter().filter_map(|(k, v)| Some(format!("{} for {}", short(k), short(v.get("g")?.as_str()?)))).collect();
        out.push(format!("holds {} [{}] [{}] own choices still out [{}] waits [{}]", ["A", "B", "C"][d], folders.join(", "), pages.join(", "), kept.join(", "), waits.join(", ")));
    }
    out.join(" || ")
}

fn ardia_sync_merge_wall(h: &str) -> i64 {
    ardia_state::sync_engine::hlc_wall(h)
}

struct Ended { told: String, wrong: bool, only_place: bool, detail: String, missed: Vec<&'static str>, late: bool, both: usize }

fn go(way: &Way, detail: bool) -> Ended {
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let start = Start { joins_last: true, kind: 1, pins: 1, hidden: [false; 3], share: false, both: false };
    let (rig, _first) = if way.old { last_to_join(&start) } else { (plain_start(), tmp()) };
    let turns = |n: usize| for _ in 0..n { for d in [2, 1, 0] { rig.m[d].cycles(1); } };
    turns(way.settled);
    let (path, words) = (pstr(rig.folder.path()), rig.m[0].words());
    let mut missed = Vec::new();
    let joined_folders = look(&rig, way.maker).folders.len();
    let first = ardia_state::store::now_ms() - real;
    let into = rig.find(way.maker, SPOTS[way.page]).is_some_and(|tab| {
        if way.new { rig.act(way.maker, Action::GroupTabs { tabs: vec![tab], name: "Made".into(), pinned: true }); return look(&rig, way.maker).folders.len() > joined_folders; }
        let s = rig.m[way.maker].store.snapshot();
        let group = rig.find(way.maker, SPOTS[1]).and_then(|t| s.group_of(t.as_str()).map(|g| g.id.clone()));
        group.is_some_and(|group| { rig.act(way.maker, Action::AddToGroup { group, tabs: vec![tab.clone()] }); rig.m[way.maker].store.snapshot().group_of(tab.as_str()).is_some() })
    });
    if !into { missed.push("folder"); }
    let second = match way.second {
        1 => moved_to(&rig, 2, 0, 7),
        2 => moved_to(&rig, 2, 1, 7),
        3 => rig.find(2, SPOTS[5]).is_some_and(|tab| { rig.act(2, Action::RenameTab { tab, title: Some("Named".into()) }); true }),
        _ => true,
    };
    if !second { missed.push("step 2"); }
    turns(way.rounds);
    let changer = if way.who < 3 { way.who } else { 1 };
    if way.who < 3 { rig.m[way.who].engine.stop(false); }
    let changed = match way.address { 1 => moved_to(&rig, changer, 5, 6), 2 => moved_to(&rig, changer, 0, 6), 3 => moved_to(&rig, changer, 1, 6), _ => true };
    if !changed { missed.push("address"); }
    let back = ardia_state::store::now_ms() - real;
    if way.who < 3 && rig.m[way.who].engine.enter_phrase(&path, &words).is_err() { missed.push("rejoin"); }
    turns(12);
    let looks = |rig: &Rig| (0..3).map(|d| look(rig, d)).collect::<Vec<_>>();
    let tell = |all: &[Look]| all.iter().map(told_look).collect::<Vec<_>>().join(" / ");
    let early = tell(&looks(&rig));
    turns(12);
    let all = looks(&rig);
    let place = |l: &Look| { let mut order = l.order.clone(); order.sort(); (order, l.folders.clone()) };
    let pages = |l: &Look| l.keys.keys().cloned().collect::<Vec<_>>();
    let wrong = all.windows(2).any(|two| place(&two[0]) != place(&two[1]) || pages(&two[0]) != pages(&two[1]));
    let only_place = all.windows(2).all(|two| pages(&two[0]) == pages(&two[1]));
    let told = tell(&all);
    Ended { both: (0..3).map(|d| both_at_once(&rig, d)).sum(), late: told != early, wrong, only_place, missed, detail: if detail { format!("folder made at {first}, rejoined at {back} || {}", shared(&rig, real)) } else { String::new() }, told }
}

#[test]
fn needed_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for old in [true, false] { for settled in [0, 6] { for maker in 0..3 { for page in [5, 0] { for new in [true, false] { for second in 0..4 { for rounds in [0, 1, 3] { for address in 0..4 { for who in 0..4 {
        ways.push(Way { old, settled, maker, page, new, second, rounds, address, who });
    } } } } } } } } }
    let started = std::time::Instant::now();
    let safe = |way: &Way, detail: bool| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| go(way, detail))).ok();
    let rows: Vec<_> = ways.par_iter().filter(|_| started.elapsed().as_secs() < 800).map(|way| (*way, safe(way, false))).collect();
    println!("CASE sum {} of {} ways | {:?}", rows.len(), ways.len(), started.elapsed());
    for (way, end) in &rows {
        match end {
            None => println!("CASE way PANIC | {}", way.told()),
            Some(end) if end.wrong || !end.missed.is_empty() => println!("CASE way {} | {} | missed {:?} | {} | both {}", if !end.wrong { "fine" } else if end.only_place { "WRONG place" } else { "WRONG page" }, way.told(), end.missed, if end.wrong { end.told.as_str() } else { "" }, end.both),
            Some(end) => println!("CASE way fine | {} | missed [] | both {}", way.told(), end.both),
        }
    }
    let mut wrong: Vec<Way> = rows.iter().filter(|(_, end)| end.as_ref().is_some_and(|end| end.wrong && end.missed.is_empty())).map(|(way, _)| *way).collect();
    wrong.sort_by_key(|way| way.steps());
    let (plain, old): (Vec<Way>, Vec<Way>) = wrong.into_iter().partition(|way| !way.old);
    let told: Vec<String> = plain.into_iter().take(8).chain(old.into_iter().take(14)).collect::<Vec<_>>().par_iter().map(|way| safe(way, true).map_or("PANIC".into(), |end| format!("{} {} | late {} | {} | {}", if end.wrong { "WRONG" } else { "fine now" }, way.told(), end.late, end.told, end.detail))).collect();
    for row in told { println!("CASE detail {row}"); }
}

const DEEDS: [&str; 13] = ["a pin into a new folder", "a synced Top App into the existing folder", "a pin into the existing folder", "a page out of its folder", "a new page in a new folder", "a new page as a pin", "a new page as a Top App", "a pin removed", "the folder renamed", "a pin renamed", "two pins into a new folder", "a pin's address changed", "a page out of its folder as an ordinary tab (as on main, #18459)"];

fn does(rig: &Rig, d: usize, deed: usize) -> bool {
    let into_new = |pages: &[usize]| {
        let before = look(rig, d).folders.len();
        let tabs: Vec<TabId> = pages.iter().filter_map(|u| rig.find(d, SPOTS[*u])).collect();
        if tabs.len() != pages.len() { return false; }
        rig.act(d, Action::GroupTabs { tabs, name: "Made".into(), pinned: true });
        look(rig, d).folders.len() == before + 1
    };
    match deed {
        0 => into_new(&[5]),
        1 | 2 => {
            if deed == 1 && !look(rig, d).order.contains(&format!("+{}", CODES[5])) { return false; }
            let s = rig.m[d].store.snapshot();
            let (Some(tab), Some(member)) = (rig.find(d, SPOTS[5]), rig.find(d, SPOTS[1])) else { return false };
            let Some(group) = s.group_of(member.as_str()).map(|g| g.id.clone()) else { return false };
            rig.act(d, Action::DropIntoGroup { group: group.clone(), tabs: vec![tab.clone()] });
            rig.m[d].store.snapshot().group_of(tab.as_str()).is_some_and(|g| g.id == group)
        }
        3 => {
            let Some(tab) = rig.find(d, SPOTS[1]) else { return false };
            rig.act(d, Action::RemoveFromGroups { tabs: vec![tab.clone()] });
            rig.act(d, Action::SetPin { tab: tab.clone(), pin: Some(TabPin::Row) });
            rig.m[d].store.snapshot().group_of(tab.as_str()).is_none() && rig.find(d, SPOTS[1]).is_some()
        }
        4 => rig.pin(d, SPOTS[2], "folder"),
        5 => rig.pin(d, SPOTS[2], "row"),
        6 => rig.pin(d, SPOTS[2], "Top App"),
        7 => rig.unpin(d, SPOTS[5]),
        8 => renamed(rig, d, 1, "Other"),
        9 => rig.find(d, SPOTS[5]).is_some_and(|tab| { rig.act(d, Action::RenameTab { tab, title: Some("Named".into()) }); true }),
        10 => into_new(&[5, 0]),
        11 => moved_to(rig, d, 5, 6),
        _ => {
            let Some(tab) = rig.find(d, SPOTS[1]) else { return false };
            rig.act(d, Action::RemoveFromGroups { tabs: vec![tab.clone()] });
            rig.find(d, SPOTS[1]).is_none() && rig.m[d].store.snapshot().tabs.contains_key(&tab)
        }
    }
}

fn titles(rig: &Rig, d: usize) -> Vec<String> {
    let s = rig.m[d].store.snapshot();
    let mut out: Vec<String> = s.tabs.values().filter(|t| t.profile_id == rig.p[d] && t.custom_title.is_some()).filter_map(|t| Some(format!("{}={}", code(t.pin_home()), t.custom_title.clone()?))).collect();
    out.sort();
    out.dedup();
    out
}

fn everyday(old: bool, deed: usize, off: bool, restart: bool, d: usize, trace: bool) -> (String, bool, Vec<String>) {
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let start = Start { joins_last: true, kind: 1, pins: 1, hidden: [false; 3], share: false, both: false };
    let (mut rig, _first) = if old { last_to_join(&start) } else { (plain_start(), tmp()) };
    let turns = |rig: &Rig, n: usize| for _ in 0..n { for d in [2, 1, 0] { rig.m[d].cycles(1); } };
    turns(&rig, 6);
    if deed == 1 {
        if let Some(tab) = rig.find(0, SPOTS[5]) { rig.act(0, Action::SetPin { tab, pin: Some(TabPin::TILE) }); }
        turns(&rig, 6);
    }
    let (path, words) = (pstr(rig.folder.path()), rig.m[0].words());
    let mut traced = Vec::new();
    let mut at = |rig: &Rig, when: &str| if trace { traced.push(format!("{when} ({}) || {}", ardia_state::store::now_ms() - real, shared(rig, real))); };
    let mut done = false;
    if !off { done = does(&rig, d, deed); at(&rig, "after the change"); }
    rig.m[d].engine.stop(false);
    at(&rig, "after turning off");
    if off { done = does(&rig, d, deed); at(&rig, "after the change"); }
    if restart { rig.restart(d); }
    let arranged = |rig: &Rig, d: usize| { let mut l = look(rig, d); l.order.sort(); (l.order, l.folders, titles(rig, d)) };
    let want = arranged(&rig, d);
    let joined = rig.m[d].engine.enter_phrase(&path, &words).is_ok();
    at(&rig, "after joining");
    for n in 1..=3 { rig.m[d].cycles(1); at(&rig, &format!("after its sync {n}")); }
    turns(&rig, 12);
    at(&rig, "at the end");
    let end: Vec<_> = (0..3).map(|d| arranged(&rig, d)).collect();
    let alike = end.windows(2).all(|two| two[0] == two[1]);
    let kept = end.iter().filter(|e| **e == want).count();
    let double: usize = (0..3).map(|d| both_at_once(&rig, d)).sum();
    let told = |e: &(Vec<String>, Vec<String>, Vec<String>)| format!("{} # {} # {}", e.0.join(","), e.1.join(","), e.2.join(","));
    let verdict = if !done || !joined { "NOT REACHED" } else if !alike { "DIFFERENT" } else if kept == 3 { "right" } else { "UNDONE everywhere" };
    (format!("{verdict} | {} | {} | {}, restart {restart} | on {} | loose and in a folder at once: {double} | wanted {} | {}", if old { "old keys" } else { "plain start" }, DEEDS[deed], if off { "while OFF" } else { "just before turning off" }, ["A", "B", "C"][d], told(&want), end.iter().map(told).collect::<Vec<_>>().join(" / ")), verdict == "DIFFERENT", traced)
}

#[test]
fn everyday_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for old in [false, true] { for deed in 0..DEEDS.len() { for off in [false, true] { for restart in [false, true] { for d in 0..3 { ways.push((old, deed, off, restart, d)); } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| std::panic::catch_unwind(|| everyday(w.0, w.1, w.2, w.3, w.4, false).0).unwrap_or_else(|_| format!("PANIC {w:?}"))).collect();
    for row in rows { println!("CASE day {row}"); }
    for (deed, off) in [(0, true), (2, true), (3, true), (12, true)] { for row in everyday(false, deed, off, false, 1, true).2 { println!("CASE trace {} {} | {row}", DEEDS[deed], if off { "while off" } else { "before" }); } }
}

fn both_at_once(rig: &Rig, d: usize) -> usize {
    let s = rig.m[d].store.snapshot();
    s.tabs.values().filter(|t| t.profile_id == rig.p[d] && t.pin.is_some() && s.groups.values().any(|g| g.pinned && g.tab_ids.contains(&t.id))).count()
}

const MOVES: [&str; 5] = ["into its own new folder", "to the Top Apps", "removes it", "as a loose row", "into the existing folder"];

fn moves(rig: &Rig, e: usize, page: usize, how: usize) -> bool {
    let Some(tab) = rig.find(e, SPOTS[page]) else { return false };
    let member = rig.m[e].store.snapshot().group_of(tab.as_str()).map(|g| g.id.clone());
    let loosen = |pin: TabPin| {
        if member.is_some() { rig.act(e, Action::RemoveFromGroups { tabs: vec![tab.clone()] }); }
        rig.act(e, Action::SetPin { tab: tab.clone(), pin: Some(pin) });
    };
    match how {
        0 => { rig.act(e, Action::GroupTabs { tabs: vec![tab.clone()], name: "There".into(), pinned: true }); rig.m[e].store.snapshot().group_of(tab.as_str()).is_some_and(|g| g.name == "There") }
        1 => { loosen(TabPin::TILE); both_at_once(rig, e) == 0 && rig.find(e, SPOTS[page]).is_some() }
        2 => rig.unpin(e, SPOTS[page]),
        3 => { if member.is_none() { return false; } loosen(TabPin::Row); both_at_once(rig, e) == 0 && rig.find(e, SPOTS[page]).is_some() }
        _ => {
            if member.is_some() { return false; }
            let s = rig.m[e].store.snapshot();
            let Some(group) = rig.find(e, SPOTS[1]).and_then(|t| s.group_of(t.as_str()).map(|g| g.id.clone())) else { return false };
            rig.act(e, Action::DropIntoGroup { group, tabs: vec![tab.clone()] });
            rig.m[e].store.snapshot().group_of(tab.as_str()).is_some()
        }
    }
}

fn newer(old: bool, deed: usize, off: bool, how: usize, d: usize, e: usize) -> String {
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let start = Start { joins_last: true, kind: 1, pins: 1, hidden: [false; 3], share: false, both: false };
    let (rig, _first) = if old { last_to_join(&start) } else { (plain_start(), tmp()) };
    let turns = |n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    turns(6, &[2, 1, 0]);
    let (path, words, page) = (pstr(rig.folder.path()), rig.m[0].words(), if deed == 3 { 1 } else { 5 });
    let mut done = false;
    if !off { done = does(&rig, d, deed); }
    rig.m[d].engine.stop(false);
    if off { done = does(&rig, d, deed); }
    let moved = moves(&rig, e, page, how);
    let others: Vec<usize> = (0..3).filter(|x| *x != d).collect();
    turns(3, &others);
    let arranged = |d: usize| { let mut l = look(&rig, d); l.order.sort(); (l.order, l.folders) };
    let want = arranged(e);
    let joined = rig.m[d].engine.enter_phrase(&path, &words).is_ok();
    turns(14, &[2, 1, 0]);
    let end: Vec<_> = (0..3).map(arranged).collect();
    let places = |d: usize| look(&rig, d).order.iter().filter(|x| x.trim_start_matches(['-', '+']).rsplit('/').next() == Some(CODES[page])).count();
    let once = (0..3).all(|d| places(d) == usize::from(how != 2));
    let double: usize = (0..3).map(|d| both_at_once(&rig, d)).sum();
    let told = |e: &(Vec<String>, Vec<String>)| format!("{} # {}", e.0.join(","), e.1.join(","));
    let verdict = if !done || !moved || !joined { "NOT REACHED" } else if end.windows(2).any(|two| two[0] != two[1]) { "DIFFERENT" } else if end[0] != want { "OLDER CHANGE WON" } else { "right" };
    let name = |d: usize| ["A", "B", "C"][d];
    format!("{verdict} | {} | {}: {} {} | then {} {} | X in one place {once} | loose and in a folder at once: {double} | wanted {} | {}", if old { "old keys" } else { "plain start" }, name(d), DEEDS[deed], if off { "while OFF" } else { "just before turning off" }, name(e), MOVES[how], told(&want), end.iter().map(told).collect::<Vec<_>>().join(" / "))
}

#[test]
fn newer_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for old in [false, true] { for deed in [0, 2, 3] { for off in [false, true] { for how in 0..MOVES.len() { for d in 0..3 { for e in 0..3 { if d != e { ways.push((old, deed, off, how, d, e)); } } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| std::panic::catch_unwind(|| newer(w.0, w.1, w.2, w.3, w.4, w.5)).unwrap_or_else(|_| format!("PANIC {w:?}"))).collect();
    for row in rows { println!("CASE newer {row}"); }
}

const NEST: [&str; 6] = ["page out of the inner folder into the outer one", "inner folder ungrouped", "page from the outer folder into the inner one", "inner folder moved to the top level", "page out of the inner folder, loose", "loose page into the inner folder"];
const AFTER: [&str; 6] = ["nothing later", "moves the page loose", "moves the page into a new folder", "renames the inner folder", "ungroups the inner folder", "puts the page straight into the outer folder"];
const KIND: [&str; 3] = ["plain start", "old keys", "old keys, C changed a page and renamed Outer"];

fn group_named(rig: &Rig, d: usize, names: &[&str]) -> Option<ardia_state::GroupId> {
    let s = rig.m[d].store.snapshot();
    s.groups.values().find(|g| g.pinned && g.profile_id == rig.p[d] && names.contains(&g.name.as_str())).map(|g| g.id.clone())
}

fn into(rig: &Rig, d: usize, page: usize, names: &[&str]) -> bool {
    let (Some(tab), Some(group)) = (rig.find(d, SPOTS[page]), group_named(rig, d, names)) else { return false };
    if rig.m[d].store.snapshot().group_of(tab.as_str()).is_some_and(|g| g.id != group) { rig.act(d, Action::RemoveFromGroups { tabs: vec![tab.clone()] }); }
    rig.act(d, Action::DropIntoGroup { group: group.clone(), tabs: vec![tab.clone()] });
    rig.m[d].store.snapshot().group_of(tab.as_str()).is_some_and(|g| g.id == group)
}

fn loosened(rig: &Rig, d: usize, page: usize) -> bool {
    let Some(tab) = rig.find(d, SPOTS[page]) else { return false };
    rig.act(d, Action::RemoveFromGroups { tabs: vec![tab.clone()] });
    for _ in 0..3 { if rig.m[d].store.snapshot().group_of(tab.as_str()).is_some() { rig.act(d, Action::RemoveFromGroups { tabs: vec![tab.clone()] }); } }
    rig.act(d, Action::SetPin { tab: tab.clone(), pin: Some(TabPin::Row) });
    rig.m[d].store.snapshot().group_of(tab.as_str()).is_none() && rig.find(d, SPOTS[page]).is_some()
}

fn place_of(rig: &Rig, d: usize, page: usize) -> String {
    let s = rig.m[d].store.snapshot();
    let Some(tab) = rig.find(d, SPOTS[page]) else { return "GONE".into() };
    let mut path = Vec::new();
    let mut at = s.group_of(tab.as_str()).cloned();
    while let Some(g) = at { path.insert(0, g.name.clone()); at = g.parent_id.as_ref().and_then(|id| s.groups.get(id)).cloned(); if path.len() > 6 { break; } }
    if path.is_empty() { "loose".into() } else { path.join(">") }
}

fn nested_start(kind: usize, single: bool) -> (Rig, tempfile::TempDir) {
    let m: Vec<Mac> = (0..3).map(|n| mac(&format!("pc-{n}"))).collect();
    let p: Vec<ProfileId> = m.iter().map(|_| default_profile()).collect();
    let (rig, first) = (Rig { folder: tmp(), m, p, away: vec![false; 3] }, tmp());
    let fill = |d: usize| {
        folders_on(&rig.m[d], &rig.p[d], &[(SPOTS[1], "Outer", None), (SPOTS[0], "Inner", Some("Outer"))]);
        rig.pin(d, SPOTS[3], "row");
        if !single { rig.pin(d, SPOTS[2], "row"); assert!(into(&rig, d, 2, &["Inner"]), "the second page goes into the inner folder"); }
    };
    let turns = |n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    let path = pstr(rig.folder.path());
    fill(0);
    if kind == 0 {
        for d in [1, 2] { rig.show(d); }
        rig.m[0].engine.turn_on(&path).unwrap();
        rig.m[0].cycles(2);
        for d in [1, 2] { rig.m[d].engine.enter_phrase(&path, &rig.m[0].words()).unwrap(); turns(2, &[2, 1, 0]); }
    } else {
        fill(1);
        rig.show(2);
        rig.m[1].engine.turn_on(&pstr(first.path())).unwrap();
        rig.m[1].cycles(2);
        rig.m[2].engine.enter_phrase(&pstr(first.path()), &rig.m[1].words()).unwrap();
        turns(6, &[2, 1]);
        for d in [1, 2] { rig.m[d].engine.stop(false); }
        if kind == 2 {
            assert!(moved_to(&rig, 2, 1, 5), "C changes the page in the outer folder");
            let group = group_named(&rig, 2, &["Outer"]).unwrap();
            rig.act(2, Action::UpdateGroup { group, patch: ardia_state::actions::GroupPatch { name: Some("Team".into()), ..Default::default() } });
        }
        rig.m[0].engine.turn_on(&path).unwrap();
        rig.m[0].cycles(2);
        rig.m[1].engine.enter_phrase(&path, &rig.m[0].words()).unwrap();
        turns(6, &[1, 0]);
        rig.m[2].engine.enter_phrase(&path, &rig.m[0].words()).unwrap();
    }
    turns(8, &[2, 1, 0]);
    (rig, first)
}

type NestWay = (usize, bool, usize, bool, usize, usize, usize);

fn nest_row(way: NestWay, detail: bool) -> (String, bool) {
    let (kind, single, deed, off, later, d, e) = way;
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (rig, _first) = nested_start(kind, single);
    let turns = |n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    let shape = |d: usize| whole_shape(&rig, d).join("; ");
    let begin: Vec<String> = (0..3).map(shape).collect();
    let page = match deed { 2 => 1, 5 => 3, _ => 0 };
    let (inner, outer) = (["Inner"], ["Outer", "Team"]);
    let act = || match deed {
        0 => into(&rig, d, 0, &outer),
        1 => group_named(&rig, d, &inner).is_some_and(|group| { rig.act(d, Action::Ungroup { group }); group_named(&rig, d, &inner).is_none() }),
        2 => into(&rig, d, 1, &inner),
        3 => group_named(&rig, d, &inner).is_some_and(|group| { rig.act(d, Action::MoveGroup { group: group.clone(), before: None, pinned: true, parent: None }); rig.m[d].store.snapshot().groups.get(&group).is_some_and(|g| g.parent_id.is_none()) }),
        4 => loosened(&rig, d, 0),
        _ => into(&rig, d, 3, &inner),
    };
    let alike_start = begin.windows(2).all(|two| two[0] == two[1]);
    let mut done = false;
    if !off { done = act(); }
    let made_at = ardia_state::store::now_ms() - real;
    rig.m[d].engine.stop(false);
    if off { done = act(); }
    let mine = shape(d);
    let mine_at = place_of(&rig, d, page);
    let (path, words) = (pstr(rig.folder.path()), rig.m[(d + 1) % 3].words());
    let later_at = ardia_state::store::now_ms() - real;
    let changed = match later {
        0 => true,
        1 => place_of(&rig, e, page) != "loose" && loosened(&rig, e, page),
        2 => rig.find(e, SPOTS[page]).is_some_and(|tab| {
            if rig.m[e].store.snapshot().group_of(tab.as_str()).is_some() && !loosened(&rig, e, page) { return false; }
            rig.act(e, Action::GroupTabs { tabs: vec![tab], name: "There".into(), pinned: true });
            place_of(&rig, e, page) == "There"
        }),
        3 => group_named(&rig, e, &inner).is_some_and(|group| { rig.act(e, Action::UpdateGroup { group, patch: ardia_state::actions::GroupPatch { name: Some("Named".into()), ..Default::default() } }); true }),
        4 => group_named(&rig, e, &inner).is_some_and(|group| { rig.act(e, Action::Ungroup { group }); group_named(&rig, e, &inner).is_none() }),
        _ => !outer.contains(&place_of(&rig, e, page).as_str()) && into(&rig, e, page, &outer),
    };
    let others: Vec<usize> = (0..3).filter(|x| *x != d).collect();
    turns(4, &others);
    let theirs = shape(e);
    let joined = rig.m[d].engine.enter_phrase(&path, &words).is_ok();
    turns(14, &[2, 1, 0]);
    let early: Vec<String> = (0..3).map(shape).collect();
    turns(10, &[2, 1, 0]);
    let end: Vec<String> = (0..3).map(shape).collect();
    let places: Vec<String> = (0..3).map(|d| place_of(&rig, d, page)).collect();
    let double: usize = (0..3).map(|d| both_at_once(&rig, d)).sum();
    let alike = end.windows(2).all(|two| two[0] == two[1]);
    let had: Vec<usize> = [0, 1, 2, 3, 5].into_iter().filter(|u| rig.find(d, SPOTS[*u]).is_some() || begin.iter().any(|b| b.contains(SPOTS[*u]))).collect();
    let lost = had.iter().any(|u| (0..3).any(|d| rig.find(d, SPOTS[*u]).is_none()));
    let verdict = if !alike_start { "NOT REACHED start differs" } else if !done { "NOT REACHED deed" } else if !changed { "NOT REACHED later" } else if !joined { "NOT REACHED joining" } else if lost { "PAGE GONE" } else if !alike { "DIFFERENT" } else if end[0] == mine { "own" } else if end[0] == theirs { if later == 0 { "undone" } else { "theirs" } } else { "mixed" };
    let name = |d: usize| ["A", "B", "C"][d];
    let more = if detail { format!(" || own change at {made_at}, later change at {later_at} || {}", shared(&rig, real)) } else { String::new() };
    (format!("{verdict} | {} | inner folder with {} | {}: {} | {} | {} | page is: A {} / B {} / C {} | own place {mine_at} | loose and in a folder at once: {double} | late {} | {}{more}", KIND[kind], if single { "one page" } else { "two pages" }, name(d), NEST[deed], if off { "while OFF" } else { "just before turning off" }, if later == 0 { "nothing later".into() } else { format!("{} later {}", name(e), AFTER[later]) }, places[0], places[1], places[2], early != end, end.iter().map(|x| x.replace("https://", "").replace(".example/", "")).collect::<Vec<_>>().join(" / ")), matches!(verdict, "DIFFERENT" | "PAGE GONE") || double > 0)
}

#[test]
fn inner_folders_table() {
    use rayon::prelude::*;
    let mut ways: Vec<NestWay> = Vec::new();
    for kind in 0..3 { for single in [false, true] { for deed in 0..NEST.len() { for off in [false, true] { for later in 0..AFTER.len() { for d in 0..3 { for e in 0..3 {
        if d != e && (later > 0 || e == (d + 1) % 3) { ways.push((kind, single, deed, off, later, d, e)); }
    } } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| (*w, std::panic::catch_unwind(|| nest_row(*w, false)).unwrap_or_else(|_| (format!("PANIC | {} | {w:?}", KIND[w.0]), false)))).collect();
    for (_, (row, _)) in &rows { println!("CASE inner {row}"); }
    let mut picked = Vec::new();
    for kind in 0..3 { for deed in 0..NEST.len() { for later in 0..AFTER.len() {
        if let Some((w, _)) = rows.iter().find(|(w, r)| r.1 && w.0 == kind && w.2 == deed && w.4 == later) { picked.push(*w); }
    } } }
    let told: Vec<String> = picked.into_par_iter().take(40).map(|w| std::panic::catch_unwind(|| nest_row(w, true).0).unwrap_or("PANIC".into())).collect();
    for row in told { println!("CASE deep {row}"); }
}

const ELSE_DOES: [&str; 8] = ["nothing", "removes the pin", "ungroups the folder", "moves the folder into another one", "moves the folder two levels deep", "moves the folder out to the top level", "moves the folder into another one, which the third computer renames", "moves the folder three levels deep"];
const WHEN: [&str; 3] = ["EARLIER", "LATER", "earlier, but sent only afterwards"];

fn spot_of(rig: &Rig, d: usize, page: usize) -> String {
    let place = place_of(rig, d, page);
    if place != "loose" { return place; }
    let s = rig.m[d].store.snapshot();
    let tab = rig.find(d, SPOTS[page]).unwrap();
    if s.tabs[&tab].pin.as_ref().is_some_and(|p| p.is_tile()) { "Top App".into() } else { "loose".into() }
}

fn shelf_start(kind: usize, two: bool, what: usize) -> (Rig, tempfile::TempDir) {
    let m: Vec<Mac> = (0..3).map(|n| mac(&format!("pc-{n}"))).collect();
    let p: Vec<ProfileId> = m.iter().map(|_| default_profile()).collect();
    let (rig, first) = (Rig { folder: tmp(), m, p, away: vec![false; 3] }, tmp());
    let fill = |d: usize| {
        let mut made = vec![(SPOTS[4], "Case", None), (SPOTS[1], "Shelf", (what == 5).then_some("Case"))];
        if matches!(what, 4 | 7) { made.push((SPOTS[0], "Nook", Some("Case"))); }
        if what == 7 { made.push((SPOTS[7], "Den", Some("Nook"))); }
        folders_on(&rig.m[d], &rig.p[d], &made);
        rig.pin(d, SPOTS[3], "row");
        if two { rig.pin(d, SPOTS[2], "row"); assert!(into(&rig, d, 2, &["Shelf"]), "the second page goes into the folder"); }
    };
    let turns = |n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    let path = pstr(rig.folder.path());
    fill(0);
    if kind == 0 || kind == 3 {
        if kind == 3 { fill(1); } else { rig.show(1); }
        rig.show(2);
        rig.m[0].engine.turn_on(&path).unwrap();
        rig.m[0].cycles(2);
        for d in [1, 2] { rig.m[d].engine.enter_phrase(&path, &rig.m[0].words()).unwrap(); turns(2, &[2, 1, 0]); }
    } else {
        fill(1);
        rig.show(2);
        rig.m[1].engine.turn_on(&pstr(first.path())).unwrap();
        rig.m[1].cycles(2);
        rig.m[2].engine.enter_phrase(&pstr(first.path()), &rig.m[1].words()).unwrap();
        turns(6, &[2, 1]);
        for d in [1, 2] { rig.m[d].engine.stop(false); }
        if kind == 2 {
            assert!(moved_to(&rig, 2, 4, 5), "C changes the page in the other folder");
            let group = group_named(&rig, 2, &["Case"]).unwrap();
            rig.act(2, Action::UpdateGroup { group, patch: ardia_state::actions::GroupPatch { name: Some("Team".into()), ..Default::default() } });
        }
        rig.m[0].engine.turn_on(&path).unwrap();
        rig.m[0].cycles(2);
        rig.m[1].engine.enter_phrase(&path, &rig.m[0].words()).unwrap();
        turns(6, &[1, 0]);
        rig.m[2].engine.enter_phrase(&path, &rig.m[0].words()).unwrap();
    }
    turns(8, &[2, 1, 0]);
    (rig, first)
}

type OrderWay = (usize, bool, usize, usize, usize, bool, usize, usize);

fn order_row(way: OrderWay, detail: bool) -> (String, bool) {
    let (kind, two, mode, what, when, off, d, e) = way;
    let out_again = mode > 0;
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(kind, two, what);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    let shape = |rig: &Rig, d: usize| whole_shape(rig, d).join("; ").replace("https://", "").replace(".example/", "");
    let begin: Vec<String> = (0..3).map(|d| shape(&rig, d)).collect();
    let alike_start = begin.windows(2).all(|two| two[0] == two[1]);
    let page = 3;
    let mates: Vec<usize> = [1, 2, 5].into_iter().filter(|u| rig.find(d, SPOTS[*u]).is_some() && place_of(&rig, d, *u).ends_with("Shelf")).collect();
    let others: Vec<usize> = (0..3).filter(|x| *x != d).collect();
    let folder_key = { let s = rig.m[d].store.snapshot(); group_named(&rig, d, &["Shelf"]).map(|g| s.groups[&g].pin_key().to_owned()).unwrap_or_default() };
    let page_key = { let s = rig.m[d].store.snapshot(); rig.find(d, SPOTS[page]).map(|t| s.tabs[&t].pin_key().to_owned()).unwrap_or_default() };
    let own = |rig: &Rig| {
        if mode == 2 {
            let Some(tab) = rig.find(d, SPOTS[page]) else { return false };
            if spot_of(rig, d, page) != "loose" { return false; }
            rig.act(d, Action::SetPin { tab, pin: Some(TabPin::TILE) });
            return spot_of(rig, d, page) == "Top App";
        }
        let went = into(rig, d, page, &["Shelf"]);
        if !went || !out_again { return went; }
        let Some(tab) = rig.find(d, SPOTS[page]) else { return false };
        rig.act(d, Action::RemoveFromGroups { tabs: vec![tab.clone()] });
        rig.act(d, Action::SetPin { tab, pin: Some(TabPin::TILE) });
        spot_of(rig, d, page) == "Top App"
    };
    let theirs = |rig: &Rig| match what {
        0 => true,
        1 => rig.unpin(e, SPOTS[page]),
        2 => group_named(rig, e, &["Shelf"]).is_some_and(|group| { rig.act(e, Action::Ungroup { group }); group_named(rig, e, &["Shelf"]).is_none() }),
        5 => group_named(rig, e, &["Shelf"]).is_some_and(|group| {
            rig.act(e, Action::MoveGroup { group: group.clone(), before: None, pinned: true, parent: None });
            rig.m[e].store.snapshot().groups.get(&group).is_some_and(|g| g.parent_id.is_none())
        }),
        _ => {
            let into: &[&str] = match what { 4 => &["Nook"], 7 => &["Den"], _ => &["Case", "Team"] };
            let (Some(group), Some(parent)) = (group_named(rig, e, &["Shelf"]), group_named(rig, e, into)) else { return false };
            if what == 6 {
                let third = 3 - d - e;
                let Some(case) = group_named(rig, third, &["Case", "Team"]) else { return false };
                rig.act(third, Action::UpdateGroup { group: case, patch: ardia_state::actions::GroupPatch { name: Some("Named".into()), ..Default::default() } });
            }
            rig.act(e, Action::MoveGroup { group: group.clone(), before: None, pinned: true, parent: Some(parent.clone()) });
            rig.m[e].store.snapshot().groups.get(&group).is_some_and(|g| g.parent_id.as_ref() == Some(&parent))
        }
    };
    let (mut went, mut did) = (false, false);
    if when == 1 {
        if !off { went = own(&rig); }
        rig.m[d].engine.stop(false);
        if off { went = own(&rig); }
        did = theirs(&rig);
        turns(&rig, 4, &others);
    } else {
        if off { rig.m[d].engine.stop(false); }
        did = theirs(&rig);
        if when == 0 { turns(&rig, 4, &others); }
        went = own(&rig);
        if !off { rig.m[d].engine.stop(false); }
        turns(&rig, 4, &others);
    }
    let own_at = crate::adapters::pinned::choices(&rig.m[d].store.snapshot(), &rig.p[d]).iter().filter(|(k, _)| **k == page_key || **k == crate::adapters::pinned::place_choice_key(&page_key)).filter_map(|(_, v)| v.as_str()).map(|h| ardia_sync_merge_wall(h) - real).max();
    let names: Vec<String> = match what { 1 => vec![format!("pin:t:{page_key}")], 2.. => vec![format!("pin:g:{folder_key}"), format!("pinn:g:{folder_key}")], _ => Vec::new() };
    let theirs_at = {
        let inner = rig.m[e].engine.inner.lock();
        let all = inner.scopes.values().flat_map(|scope| names.iter().filter_map(|n| scope.records.get(n)));
        all.map(|r| ardia_sync_merge_wall(&r.h) - real).max()
    };
    let in_time = match (own_at, theirs_at) { (Some(a), Some(b)) => if when == 0 { b < a } else { b > a }, (Some(_), None) => what == 0, _ => false };
    let (path, words) = (pstr(rig.folder.path()), rig.m[(d + 1) % 3].words());
    let joined = rig.m[d].engine.enter_phrase(&path, &words).is_ok();
    turns(&rig, 14, &[2, 1, 0]);
    let end: Vec<String> = (0..3).map(|d| shape(&rig, d)).collect();
    let spots: Vec<String> = (0..3).map(|d| spot_of(&rig, d, page)).collect();
    let mates_at: Vec<String> = mates.iter().map(|u| { let all: Vec<String> = (0..3).map(|d| spot_of(&rig, d, *u)).collect(); if all.windows(2).all(|t| t[0] == t[1]) { format!("{} {}", CODES[*u], all[0]) } else { format!("{} {}", CODES[*u], all.join("/")) } }).collect();
    let mut double: usize = (0..3).map(|d| both_at_once(&rig, d)).sum();
    let told = if detail { shared(&rig, real) } else { String::new() };
    for d in 0..3 { rig.restart(d); }
    turns(&rig, 6, &[2, 1, 0]);
    let again: Vec<String> = (0..3).map(|d| shape(&rig, d)).collect();
    let spots_again: Vec<String> = (0..3).map(|d| spot_of(&rig, d, page)).collect();
    double += (0..3).map(|d| both_at_once(&rig, d)).sum::<usize>();
    let other = if kind == 2 { "Team" } else { "Case" };
    let want: String = match (out_again, what, when == 0) {
        (_, 1, false) => "GONE".into(),
        (true, ..) => "Top App".into(),
        (false, 0 | 1, _) | (false, 2, true) => "Shelf".into(),
        (false, 2, false) => "loose".into(),
        (false, 4, _) => format!("{other}>Nook>Shelf"),
        (false, 5, _) => "Shelf".into(),
        (false, 7, _) => format!("{other}>Nook>Den>Shelf"),
        _ => mates_at.iter().map(|m| m.split_once(' ').unwrap().1.to_owned()).reduce(|a, b| if a == b { a } else { format!("THE OLD PAGES ARE APART: {a}, {b}") }).filter(|at| at.ends_with(">Shelf")).unwrap_or_else(|| format!("{other}>Shelf")),
    };
    let alike = |all: &[String]| all.windows(2).all(|two| two[0] == two[1]);
    let verdict = if !alike_start { "NOT REACHED start differs" } else if !went { "NOT REACHED own move" } else if !did { "NOT REACHED other change" } else if !joined { "NOT REACHED joining" } else if !in_time { "TIMES NOT IN ORDER" } else if !alike(&end) { "DIFFERENT" } else if !alike(&again) { "DIFFERENT AFTER A RESTART" } else if spots.iter().any(|s| *s != want) { "NOT AS EXPECTED" } else if spots_again != spots || again != end { "CHANGED BY A RESTART" } else if what != 2 && mates_at.iter().any(|m| m.ends_with("GONE")) { "OTHER PAGE GONE" } else { "right" };
    let name = |d: usize| ["A", "B", "C"][d];
    (format!("{verdict} | {} | folder with {} | {}: {} | {} | {} {} | {} | own move at {own_at:?}, other change at {theirs_at:?} | pin: {} , expected {want} | other pages: {} | loose and in a folder at once: {double} | {}{}{}", KIND[kind].replace("page and renamed Outer", "page and renamed the other folder"), if two { "two pages" } else { "one page" }, name(d), ["loose pin into the folder", "loose pin into the folder and out as a Top App", "loose pin straight to a Top App"][mode], if off { "while OFF" } else { "just before turning off" }, name(e), ELSE_DOES[what], WHEN[when], spots.join("/"), mates_at.join(", "), end.join(" / "), if again == end { String::new() } else { format!(" | after a restart {}", again.join(" / ")) }, if detail { format!(" || {told}") } else { String::new() }), !matches!(verdict, "right") && !verdict.starts_with("NOT REACHED"))
}

#[test]
fn order_table() {
    use rayon::prelude::*;
    let mut ways: Vec<OrderWay> = Vec::new();
    for kind in 0..3 { for two in [false, true] { for mode in 0..3 { for what in 0..ELSE_DOES.len() { for when in 0..3 { for off in [false, true] { for d in 0..3 { for e in 0..3 {
        if d != e && (what > 0 || (when == 0 && e == (d + 1) % 3)) { ways.push((kind, two, mode, what, when, off, d, e)); }
    } } } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| (*w, std::panic::catch_unwind(|| order_row(*w, false)).unwrap_or_else(|_| (format!("PANIC | {} | {w:?}", KIND[w.0]), false)))).collect();
    println!("CASE sum {} order rows", rows.len());
    for (_, (row, _)) in &rows { println!("CASE order {row}"); }
    let mut seen = std::collections::HashSet::new();
    let picked: Vec<OrderWay> = rows.iter().filter(|(w, r)| r.1 && seen.insert((w.0, w.2, w.3, w.4))).map(|(w, _)| *w).take(30).collect();
    let told: Vec<String> = picked.par_iter().map(|w| std::panic::catch_unwind(|| order_row(*w, true).0).unwrap_or("PANIC".into())).collect();
    for row in told { println!("CASE odd {row}"); }
}

fn left_over(rig: &Rig, d: usize, page: usize) -> String {
    let s = rig.m[d].store.snapshot();
    let all: Vec<_> = s.tabs.values().filter(|t| t.profile_id == rig.p[d] && (t.url == SPOTS[page] || t.pin_home() == SPOTS[page])).collect();
    if all.is_empty() { return "GONE".into(); }
    let place = place_of(rig, d, page);
    all.iter().map(|t| format!("{}, {}", if place == "GONE" { "ordinary tab" } else { place.as_str() }, if t.page.has_page() { "loaded" } else { "not loaded" })).collect::<Vec<_>>().join(" + ")
}

#[test]
fn ungrouped_pages_table() {
    for how in ["ungroups the folder", "removes one pin (for comparison)"] { for off in [false, true] { for loaded in ["loaded nowhere", "loaded on all", "loaded only on the one that does it"] {
        ardia_state::store::set_ticks(0);
        let real = ardia_state::store::now_ms();
        ardia_state::store::set_ticks(real);
        let (rig, _first) = shelf_start(0, true, 3);
        for d in 0..3 {
            if loaded == "loaded nowhere" || (loaded != "loaded on all" && d != 1) {
                let _ = rig.m[d].store.edit(|s| { let mut next = s.clone(); for t in std::sync::Arc::make_mut(&mut next.tabs).values_mut() { if [SPOTS[1], SPOTS[2]].contains(&t.url.as_str()) { std::sync::Arc::make_mut(t).page = ardia_state::model::TabPage::ASLEEP; } } Some((next, ())) });
            } else {
                let _ = rig.m[d].store.edit(|s| { let mut next = s.clone(); for t in std::sync::Arc::make_mut(&mut next.tabs).values_mut() { if [SPOTS[1], SPOTS[2]].contains(&t.url.as_str()) { std::sync::Arc::make_mut(t).page = ardia_state::model::TabPage::LOADED; } } Some((next, ())) });
            }
        }
        let tell = |rig: &Rig| [1, 2].map(|page| format!("page {page}: A {} / B {} / C {}", left_over(rig, 0, page), left_over(rig, 1, page), left_over(rig, 2, page))).join("; ");
        let before = tell(&rig);
        if off { rig.m[0].engine.stop(false); }
        if how.starts_with("ungroups") { let group = group_named(&rig, 1, &["Shelf"]).unwrap(); rig.act(1, Action::Ungroup { group }); } else { rig.unpin(1, SPOTS[1]); }
        let at_once = tell(&rig);
        for _ in 0..4 { for d in [2, 1] { rig.m[d].cycles(1); } if !off { rig.m[0].cycles(1); } }
        if off { rig.m[0].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[1].words()).unwrap(); }
        rig.sync(10);
        println!("CASE pages B {how} | A {} | {loaded} | before {before} | at once {at_once} | at the end {}", if off { "is off and rejoins" } else { "syncs all along" }, tell(&rig));
    } } }
}

type PairWay = (usize, bool, bool, bool, usize, bool, usize, usize);

fn pair_row(way: PairWay, detail: bool) -> (String, bool) {
    let (kind, nests, roles, swapped, order, off, d, e) = way;
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(kind, true, 0);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    rig.pin(0, SPOTS[0], "row");
    turns(&rig, 8, &[2, 1, 0]);
    let shape = |rig: &Rig, d: usize| whole_shape(rig, d).join("; ").replace("https://", "").replace(".example/", "");
    let begin: Vec<String> = (0..3).map(|d| shape(&rig, d)).collect();
    let alike = |all: &[String]| all.windows(2).all(|two| two[0] == two[1]);
    let ready = alike(&begin) && (0..3).all(|d| rig.find(d, SPOTS[0]).is_some() && rig.find(d, SPOTS[3]).is_some());
    let (x, y) = if roles { (3, 0) } else { (0, 3) };
    let key = |rig: &Rig, page: usize| { let s = rig.m[d].store.snapshot(); rig.find(d, SPOTS[page]).map(|t| s.tabs[&t].pin_key().to_owned()).unwrap_or_default() };
    let keys = [key(&rig, x), key(&rig, y)];
    let folder_key = { let s = rig.m[d].store.snapshot(); group_named(&rig, d, &["Shelf"]).map(|g| s.groups[&g].pin_key().to_owned()).unwrap_or_default() };
    let others: Vec<usize> = (0..3).filter(|n| *n != d).collect();
    let theirs = |rig: &Rig| {
        let Some(group) = group_named(rig, e, &["Shelf"]) else { return false };
        if nests {
            let Some(parent) = group_named(rig, e, &["Case", "Team"]) else { return false };
            rig.act(e, Action::MoveGroup { group: group.clone(), before: None, pinned: true, parent: Some(parent.clone()) });
            turns(rig, 4, &others);
            return rig.m[e].store.snapshot().groups.get(&group).is_some_and(|g| g.parent_id.as_ref() == Some(&parent));
        }
        rig.act(e, Action::Ungroup { group });
        turns(rig, 4, &others);
        group_named(rig, e, &["Shelf"]).is_none()
    };
    if off { rig.m[d].engine.stop(false); }
    let mut all_done = true;
    if order == 2 { all_done &= theirs(&rig); }
    all_done &= into(&rig, d, x, &["Shelf"]);
    if order == 0 { all_done &= theirs(&rig); }
    all_done &= into(&rig, d, y, &["Shelf"]);
    if swapped {
        let s = rig.m[d].store.snapshot();
        let (tab_x, tab_y) = (rig.find(d, SPOTS[x]).unwrap(), rig.find(d, SPOTS[y]).unwrap());
        let window = s.tabs[&tab_x].window_id.clone();
        let index = s.windows[&window].tab_ids.iter().position(|t| *t == tab_x).unwrap();
        rig.act(d, Action::MoveTab { tab: tab_y.clone(), window: window.clone(), index });
        let s = rig.m[d].store.snapshot();
        let at = |tab: &TabId| s.windows[&window].tab_ids.iter().position(|t| t == tab).unwrap();
        all_done &= at(&tab_y) < at(&tab_x) && place_of(&rig, d, x) == "Shelf" && place_of(&rig, d, y) == "Shelf";
    }
    if !off { rig.m[d].engine.stop(false); }
    if order == 1 { all_done &= theirs(&rig); }
    let chosen = crate::adapters::pinned::choices(&rig.m[d].store.snapshot(), &rig.p[d]);
    let at = |key: &str| chosen.get(&crate::adapters::pinned::place_choice_key(key)).and_then(|v| v.as_str()).map(|h| ardia_sync_merge_wall(h) - real);
    let (x_at, y_at) = (at(&keys[0]), at(&keys[1]));
    let theirs_at = {
        let inner = rig.m[e].engine.inner.lock();
        let names = [format!("pin:g:{folder_key}"), format!("pinn:g:{folder_key}")];
        inner.scopes.values().flat_map(|scope| names.iter().filter_map(|n| scope.records.get(n))).map(|r| ardia_sync_merge_wall(&r.h) - real).max()
    };
    let in_time = match (x_at, y_at, theirs_at) { (Some(x), Some(y), Some(o)) => match order { 0 => x < o && o < y, 1 => x < o && y < o, _ => o < x && o < y }, _ => false };
    let joined = rig.m[d].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[(d + 1) % 3].words()).is_ok();
    turns(&rig, 14, &[2, 1, 0]);
    let end: Vec<String> = (0..3).map(|d| shape(&rig, d)).collect();
    let spots = |rig: &Rig, page: usize| (0..3).map(|d| spot_of(rig, d, page)).collect::<Vec<_>>();
    let (x_is, y_is) = (spots(&rig, x), spots(&rig, y));
    let mut double: usize = (0..3).map(|d| both_at_once(&rig, d)).sum();
    let inside = if nests { let old: Vec<String> = [1, 2].iter().flat_map(|u| spots(&rig, *u)).collect(); if old[0].ends_with(">Shelf") && old.windows(2).all(|two| two[0] == two[1]) { old[0].clone() } else { format!("THE OLD PAGES ARE APART: {}", old.join(", ")) } } else { "Shelf".to_owned() };
    let told = if detail { format!(" || {}", shared(&rig, real)) } else { String::new() };
    for d in 0..3 { rig.restart(d); }
    turns(&rig, 6, &[2, 1, 0]);
    let again: Vec<String> = (0..3).map(|d| shape(&rig, d)).collect();
    double += (0..3).map(|d| both_at_once(&rig, d)).sum::<usize>();
    let (want_x, want_y) = if nests { (inside.clone(), inside) } else { match order { 0 => ("loose".into(), inside), 1 => ("loose".into(), "loose".into()), _ => (inside.clone(), inside) } };
    let verdict = if !ready { "NOT REACHED start" } else if !all_done { "NOT REACHED steps" } else if !joined { "NOT REACHED joining" } else if !in_time { "TIMES NOT IN ORDER" } else if !alike(&end) { "DIFFERENT" } else if !alike(&again) { "DIFFERENT AFTER A RESTART" } else if x_is.iter().any(|s| *s != want_x) || y_is.iter().any(|s| *s != want_y) { "NOT AS EXPECTED" } else if again != end { "CHANGED BY A RESTART" } else if double > 0 { "LOOSE AND IN A FOLDER" } else { "right" };
    let name = |d: usize| ["A", "B", "C"][d];
    (format!("{verdict} | {} | {}: X is page {}, tabs {} | {} | {} {}, {} | X at {x_at:?}, other at {theirs_at:?}, Y at {y_at:?} | X {} , expected {want_x} | Y {} , expected {want_y} | loose and in a folder at once: {double} | {}{}{told}", KIND[kind].replace("page and renamed Outer", "page and renamed the other folder"), name(d), CODES[x], if swapped { "Y before X" } else { "X before Y" }, if off { "while OFF" } else { "just before turning off" }, name(e), if nests { "moves Shelf into the other folder" } else { "ungroups Shelf" }, ["between X and Y", "after both", "before both"][order], x_is.join("/"), y_is.join("/"), end.join(" / "), if again == end { String::new() } else { format!(" | after a restart {}", again.join(" / ")) }), !matches!(verdict, "right") && !verdict.starts_with("NOT REACHED"))
}

#[test]
fn pair_table() {
    use rayon::prelude::*;
    let mut ways: Vec<PairWay> = Vec::new();
    for kind in 0..3 { for nests in [false, true] { for roles in [true, false] { for swapped in [false, true] { for order in 0..3 { for off in [false, true] { for d in 0..3 { for e in 0..3 {
        if d != e { ways.push((kind, nests, roles, swapped, order, off, d, e)); }
    } } } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| (*w, std::panic::catch_unwind(|| pair_row(*w, false)).unwrap_or_else(|_| (format!("PANIC | {} | {w:?}", KIND[w.0]), false)))).collect();
    println!("CASE sum {} pair rows", rows.len());
    for (_, (row, _)) in &rows { println!("CASE pair {row}"); }
    let mut seen = std::collections::HashSet::new();
    let picked: Vec<PairWay> = rows.iter().filter(|(w, r)| r.1 && seen.insert((w.0, w.1, w.3, w.4))).map(|(w, _)| *w).take(16).collect();
    for row in picked.par_iter().map(|w| std::panic::catch_unwind(|| pair_row(*w, true).0).unwrap_or("PANIC".into())).collect::<Vec<_>>() { println!("CASE odd {row}"); }
}

const STORY: [&str; 4] = ["one pin into the inner folder after both were ungrouped", "pin 1 into the inner folder between the two, pin 2 into the outer one after both", "control: pin 1 into the inner folder before both, pin 2 into the outer one after both", "control: both pins before both"];

type TwiceWay = (usize, usize, bool, bool, bool, usize, usize);

fn twice_row(way: TwiceWay, detail: bool) -> (String, bool) {
    let (kind, story, outer_first, swapped, off, d, e) = way;
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = nested_start(kind, true);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    rig.pin(0, SPOTS[4], "row");
    turns(&rig, 8, &[2, 1, 0]);
    let shape = |rig: &Rig, d: usize| whole_shape(rig, d).join("; ").replace("https://", "").replace(".example/", "");
    let alike = |all: &[String]| all.windows(2).all(|two| two[0] == two[1]);
    let begin: Vec<String> = (0..3).map(|d| shape(&rig, d)).collect();
    let outer = if group_named(&rig, d, &["Team"]).is_some() { "Team" } else { "Outer" };
    let ready = alike(&begin) && place_of(&rig, d, 0) == format!("{outer}>Inner") && rig.find(d, SPOTS[3]).is_some() && rig.find(d, SPOTS[4]).is_some();
    let key_of = |rig: &Rig, name: &str| { let s = rig.m[d].store.snapshot(); group_named(rig, d, &[name]).map(|g| s.groups[&g].pin_key().to_owned()).unwrap_or_default() };
    let (inner_key, outer_key) = (key_of(&rig, "Inner"), key_of(&rig, outer));
    let pin_key = |rig: &Rig, page: usize| { let s = rig.m[d].store.snapshot(); rig.find(d, SPOTS[page]).map(|t| s.tabs[&t].pin_key().to_owned()).unwrap_or_default() };
    let keys = [pin_key(&rig, 3), pin_key(&rig, 4)];
    let others: Vec<usize> = (0..3).filter(|n| *n != d).collect();
    let ungroup = |rig: &Rig, name: &str| {
        let Some(group) = group_named(rig, e, &[name]) else { return false };
        rig.act(e, Action::Ungroup { group });
        turns(rig, 4, &others);
        group_named(rig, e, &[name]).is_none()
    };
    let order = if outer_first { [outer, "Inner"] } else { ["Inner", outer] };
    let mut done = true;
    if off { rig.m[d].engine.stop(false); }
    if story == 2 { done &= into(&rig, d, 3, &["Inner"]); }
    if story == 3 { done &= into(&rig, d, 3, &["Inner"]) && into(&rig, d, 4, &[outer]); }
    if story == 3 && !off { rig.m[d].engine.stop(false); }
    done &= ungroup(&rig, order[0]);
    if story == 1 { done &= into(&rig, d, 3, &["Inner"]); }
    done &= ungroup(&rig, order[1]);
    if story == 0 { done &= into(&rig, d, 3, &["Inner"]); }
    if matches!(story, 1 | 2) { done &= into(&rig, d, 4, &[outer]); }
    let mate = if story == 0 { 0 } else { 4 };
    let at = |rig: &Rig, page: usize| { let s = rig.m[d].store.snapshot(); let tab = rig.find(d, SPOTS[page]).unwrap(); let window = s.tabs[&tab].window_id.clone(); let index = s.windows[&window].tab_ids.iter().position(|t| *t == tab).unwrap(); (tab, window, index) };
    if ready && done && story != 3 {
        let places = (place_of(&rig, d, 3), place_of(&rig, d, mate));
        let is_first = |rig: &Rig| at(rig, 3).2 < at(rig, mate).2;
        if is_first(&rig) == swapped {
            let (first, second) = if swapped { (mate, 3) } else { (3, mate) };
            let ((tab, window, _), (_, _, index)) = (at(&rig, first), at(&rig, second));
            rig.act(d, Action::MoveTab { tab, window, index });
        }
        if is_first(&rig) == swapped && story != 0 {
            let (Some(group), Some(parent)) = (group_named(&rig, d, &["Inner"]), group_named(&rig, d, &[outer])) else { return ("NOT REACHED folders".into(), false) };
            let before = if swapped { None } else { Some(at(&rig, 1.max(usize::from(rig.find(d, SPOTS[1]).is_none()) * 5)).0) };
            rig.act(d, Action::MoveGroup { group, before, pinned: true, parent: Some(parent) });
        }
        if (place_of(&rig, d, 3), place_of(&rig, d, mate)) != places { return (format!("NOT REACHED the order moves a pin | {} | {}", KIND[kind], STORY[story]), false); }
        if is_first(&rig) == swapped { return (format!("NOT REACHED no such tab order | {} | {} | swapped {swapped}", KIND[kind], STORY[story]), false); }
    }
    if !off && story != 3 { rig.m[d].engine.stop(false); }
    let mine = shape(&rig, d);
    let chosen = crate::adapters::pinned::choices(&rig.m[d].store.snapshot(), &rig.p[d]);
    let own_at = |key: &str| chosen.get(&crate::adapters::pinned::place_choice_key(key)).and_then(|v| v.as_str()).map_or(-1, |h| ardia_sync_merge_wall(h) - real);
    let gone_at = |key: &str| {
        let engine = rig.m[e].engine.inner.lock();
        let names = [format!("pin:g:{key}"), format!("pinn:g:{key}")];
        let last = engine.scopes.values().flat_map(|scope| names.iter().filter_map(|n| scope.records.get(n))).map(|r| (ardia_sync_merge_wall(&r.h) - real, r.v.is_null())).max();
        last.filter(|(_, gone)| *gone).map_or(-1, |(at, _)| at)
    };
    let (one, two, inner_gone, outer_gone) = (own_at(&keys[0]), own_at(&keys[1]), gone_at(&inner_key), gone_at(&outer_key));
    let (gone_1, gone_2) = if outer_first { (outer_gone, inner_gone) } else { (inner_gone, outer_gone) };
    let in_time = gone_1 > 0 && gone_2 > 0 && one > 0 && gone_1 < gone_2 && match story { 0 => gone_2 < one, 1 => gone_1 < one && one < gone_2 && gone_2 < two, 2 => one < gone_1 && gone_2 < two, _ => two > 0 && one < gone_1 && two < gone_1 };
    let joined = rig.m[d].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[(d + 1) % 3].words()).is_ok();
    turns(&rig, 14, &[2, 1, 0]);
    let end: Vec<String> = (0..3).map(|d| shape(&rig, d)).collect();
    let spots = |rig: &Rig, page: usize| (0..3).map(|d| spot_of(rig, d, page)).collect::<Vec<_>>();
    let (one_is, two_is) = (spots(&rig, 3), spots(&rig, 4));
    let mut double: usize = (0..3).map(|d| both_at_once(&rig, d)).sum();
    let told = if detail { format!(" || {}", shared(&rig, real)) } else { String::new() };
    for d in 0..3 { rig.restart(d); }
    turns(&rig, 6, &[2, 1, 0]);
    let again: Vec<String> = (0..3).map(|d| shape(&rig, d)).collect();
    double += (0..3).map(|d| both_at_once(&rig, d)).sum::<usize>();
    let nested = format!("{outer}>Inner");
    let (want_one, want_two): (&str, &str) = match (story, outer_first) { (0, _) => (&nested, "loose"), (1, false) => ("Inner", outer), (1, true) => (outer, outer), (2, _) => ("loose", outer), _ => ("loose", "loose") };
    let verdict = if !ready { "NOT REACHED start" } else if !done { "NOT REACHED steps" } else if !joined { "NOT REACHED joining" } else if !in_time { "TIMES NOT IN ORDER" } else if !alike(&end) { "DIFFERENT" } else if !alike(&again) { "DIFFERENT AFTER A RESTART" } else if one_is.iter().any(|s| s != want_one) || two_is.iter().any(|s| s != want_two) { "NOT AS EXPECTED" } else if again != end { "CHANGED BY A RESTART" } else if double > 0 { "LOOSE AND IN A FOLDER" } else { "right" };
    let name = |d: usize| ["A", "B", "C"][d];
    (format!("{verdict} | {} | {} | {} ungrouped first | {} | {} rejoins, {} | {} ungroups | inner gone at {inner_gone}, outer gone at {outer_gone}, pin 1 at {one}, pin 2 at {two} | pin 1 {} , expected {want_one} | pin 2 {} , expected {want_two} | loose and in a folder at once: {double} | A had {mine} | {}{}{told}", KIND[kind], STORY[story], if outer_first { "outer" } else { "inner" }, if story == 3 { "tab order as it is" } else if swapped { "pin 1 AFTER the other" } else { "pin 1 before the other" }, name(d), if off { "while OFF" } else { "just before turning off" }, name(e), one_is.join("/"), two_is.join("/"), end.join(" / "), if again == end { String::new() } else { format!(" | after a restart {}", again.join(" / ")) }), !matches!(verdict, "right") && !verdict.starts_with("NOT REACHED"))
}

#[test]
fn twice_table() {
    use rayon::prelude::*;
    let mut ways: Vec<TwiceWay> = Vec::new();
    for kind in 0..3 { for story in 0..STORY.len() { for outer_first in [false, true] { for swapped in [false, true] { for off in [false, true] { for d in 0..3 { for e in 0..3 {
        if d != e && !(story == 3 && swapped) { ways.push((kind, story, outer_first, swapped, off, d, e)); }
    } } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| (*w, std::panic::catch_unwind(|| twice_row(*w, false)).unwrap_or_else(|_| (format!("PANIC | {} | {w:?}", KIND[w.0]), false)))).collect();
    println!("CASE sum {} twice rows", rows.len());
    for (_, (row, _)) in &rows { println!("CASE twice {row}"); }
    let mut seen = std::collections::HashSet::new();
    let picked: Vec<TwiceWay> = rows.iter().filter(|(w, r)| r.1 && seen.insert((w.0, w.1, w.2, w.3))).map(|(w, _)| *w).take(16).collect();
    for row in picked.par_iter().map(|w| std::panic::catch_unwind(|| twice_row(*w, true).0).unwrap_or("PANIC".into())).collect::<Vec<_>>() { println!("CASE odd {row}"); }
}

const HOMES: [&str; 6] = ["New inside Shelf with X and P", "New inside Shelf with P only", "X and P straight into Shelf", "P alone straight into Shelf", "New at the top level with X and P", "P opened directly in Shelf"];
const MEANWHILE: [&str; 5] = ["nothing", "removes X", "ungroups Shelf", "moves Shelf into the other folder", "renames Shelf"];

type FreshWay = (usize, usize, usize, bool, bool, bool, bool, usize, usize);

fn page_marked(rig: &Rig, d: usize, page: usize, loaded: bool) {
    let _ = rig.m[d].store.edit(|s| {
        let mut next = s.clone();
        for t in std::sync::Arc::make_mut(&mut next.tabs).values_mut() {
            if t.url == SPOTS[page] { std::sync::Arc::make_mut(t).page = if loaded { ardia_state::model::TabPage::LOADED } else { ardia_state::model::TabPage::ASLEEP }; }
        }
        Some((next, ()))
    });
}

fn whereabouts(rig: &Rig, d: usize, page: usize) -> (String, usize) {
    let s = rig.m[d].store.snapshot();
    let open = s.tabs.values().filter(|t| t.profile_id == rig.p[d] && (t.url == SPOTS[page] || t.pin_home() == SPOTS[page])).count();
    let aside = s.persisted.parked_pins.get(&rig.p[d]).into_iter().flat_map(|k| &k.tabs).filter(|t| t.snapshot.url == SPOTS[page]).count();
    let place = place_of(rig, d, page);
    (if open + aside == 0 { "MISSING".into() } else if place == "GONE" { "ordinary tab".into() } else { place }, open + aside)
}

fn fresh_row(way: FreshWay, detail: bool) -> (String, bool) {
    let (kind, home, what, earlier, second, loaded, off, d, e) = way;
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(kind, false, 0);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    rig.pin(0, SPOTS[0], "row");
    turns(&rig, 8, &[2, 1, 0]);
    let shape = |rig: &Rig, d: usize| whole_shape(rig, d).join("; ").replace("https://", "").replace(".example/", "");
    let alike = |all: &[String]| all.windows(2).all(|two| two[0] == two[1]);
    let begin: Vec<String> = (0..3).map(|d| shape(&rig, d)).collect();
    let ready = alike(&begin) && (0..3).all(|d| [0, 1, 3, 4].iter().all(|u| rig.find(d, SPOTS[*u]).is_some() || (*u == 4 && kind == 2)));
    let others: Vec<usize> = (0..3).filter(|n| *n != d).collect();
    let key = |rig: &Rig, page: usize| { let s = rig.m[d].store.snapshot(); rig.find(d, SPOTS[page]).map(|t| s.tabs[&t].pin_key().to_owned()).unwrap_or_default() };
    let (x_key, shelf_key) = (key(&rig, 3), { let s = rig.m[d].store.snapshot(); group_named(&rig, d, &["Shelf"]).map(|g| s.groups[&g].pin_key().to_owned()).unwrap_or_default() });
    let theirs = |rig: &Rig| {
        let shelf = || group_named(rig, e, &["Shelf"]);
        let did = match what {
            0 => true,
            1 => rig.unpin(e, SPOTS[3]),
            2 => shelf().is_some_and(|group| { rig.act(e, Action::Ungroup { group }); shelf().is_none() }),
            3 => match (shelf(), group_named(rig, e, &["Case", "Team"])) { (Some(group), Some(parent)) => { rig.act(e, Action::MoveGroup { group: group.clone(), before: None, pinned: true, parent: Some(parent.clone()) }); rig.m[e].store.snapshot().groups.get(&group).is_some_and(|g| g.parent_id.as_ref() == Some(&parent)) } _ => false },
            _ => shelf().is_some_and(|group| { rig.act(e, Action::UpdateGroup { group, patch: ardia_state::actions::GroupPatch { name: Some("Named".into()), ..Default::default() } }); shelf().is_none() }),
        };
        turns(rig, 4, &others);
        did
    };
    let own = |rig: &Rig| {
        let window = rig.windows(d)[0].clone();
        if home == 5 {
            let Some(group) = group_named(rig, d, &["Shelf"]) else { return false };
            let tab = NewTab { url: Some(SPOTS[2].into()), background: true, group: Some(group), ..NewTab::default() };
            rig.act(d, Action::NewTab { window, tab });
            page_marked(rig, d, 2, loaded);
            return place_of(rig, d, 2) == "Shelf";
        }
        let tab = NewTab { url: Some(SPOTS[2].into()), background: true, ..NewTab::default() };
        let Some(fresh) = rig.m[d].store.dispatch(Action::NewTab { window, tab }).ok().and_then(|made| made.tab) else { return false };
        page_marked(rig, d, 2, loaded);
        let Some(x) = rig.find(d, SPOTS[3]) else { return false };
        if home < 2 || home == 4 {
            let tabs = if home == 1 { vec![fresh.clone()] } else { vec![x, fresh.clone()] };
            rig.act(d, Action::GroupTabs { tabs, name: "New".into(), pinned: true });
            if home < 2 {
                let (Some(group), Some(parent)) = (group_named(rig, d, &["New"]), group_named(rig, d, &["Shelf"])) else { return false };
                rig.act(d, Action::MoveGroup { group, before: None, pinned: true, parent: Some(parent) });
            }
        } else {
            if home == 2 && !into(rig, d, 3, &["Shelf"]) { return false; }
            let Some(group) = group_named(rig, d, &["Shelf"]) else { return false };
            rig.act(d, Action::DropIntoGroup { group, tabs: vec![fresh.clone()] });
        }
        let at = ["Shelf>New", "Shelf>New", "Shelf", "Shelf", "New"][home];
        place_of(rig, d, 2) == at && (matches!(home, 1 | 3 | 5) || place_of(rig, d, 3) == at)
    };
    let mut done = true;
    if off { rig.m[d].engine.stop(false); }
    if earlier { done &= theirs(&rig) && own(&rig); } else { done &= own(&rig); if !off && !second { rig.m[d].engine.stop(false); } done &= theirs(&rig); }
    if second { done &= into(&rig, d, 0, &["Shelf"]); }
    if !off && (earlier || second) { rig.m[d].engine.stop(false); }
    let mine = shape(&rig, d);
    let chosen = crate::adapters::pinned::choices(&rig.m[d].store.snapshot(), &rig.p[d]);
    let own_at = chosen.iter().filter(|(k, _)| **k == crate::adapters::pinned::place_choice_key(&x_key)).filter_map(|(_, v)| v.as_str()).map(|h| ardia_sync_merge_wall(h) - real).max();
    let other_at = {
        let engine = rig.m[e].engine.inner.lock();
        let names = if what == 1 { vec![format!("pin:t:{x_key}")] } else { vec![format!("pin:g:{shelf_key}"), format!("pinn:g:{shelf_key}")] };
        engine.scopes.values().flat_map(|scope| names.iter().filter_map(|n| scope.records.get(n))).map(|r| ardia_sync_merge_wall(&r.h) - real).max()
    };
    let in_time = matches!(home, 1 | 3 | 5) || what == 0 || match (own_at, other_at) { (Some(a), Some(b)) => (b < a) == earlier, _ => false };
    let joined = rig.m[d].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[(d + 1) % 3].words()).is_ok();
    turns(&rig, 14, &[2, 1, 0]);
    let end: Vec<String> = (0..3).map(|d| shape(&rig, d)).collect();
    let all = |rig: &Rig, page: usize| (0..3).map(|d| whereabouts(rig, d, page)).collect::<Vec<_>>();
    let names = |found: &[(String, usize)]| found.iter().map(|(at, _)| at.clone()).collect::<Vec<_>>();
    let (x_is, p_is, y_is) = (all(&rig, 3), all(&rig, 2), all(&rig, 0));
    let mut double: usize = (0..3).map(|d| both_at_once(&rig, d)).sum();
    let told = if detail { format!(" || {}", shared(&rig, real)) } else { String::new() };
    for d in 0..3 { rig.restart(d); }
    turns(&rig, 6, &[2, 1, 0]);
    let again: Vec<String> = (0..3).map(|d| shape(&rig, d)).collect();
    let p_again = all(&rig, 2);
    double += (0..3).map(|d| both_at_once(&rig, d)).sum::<usize>();
    let shelf = match what { 3 => "Case>Shelf", 4 => "Named", _ => "Shelf" };
    let stays = match home { 0 | 1 => format!("{shelf}>New"), 2 | 3 | 5 => shelf.to_owned(), _ => "New".to_owned() };
    let (want_x, want_p): (Option<String>, Option<String>) = match (home, what) {
        (4, 2) => (Some("New".into()), Some("New".into())),
        (0, 2) if !earlier => (Some("New".into()), Some("New".into())),
        (1, 2) if !earlier => (None, Some("New".into())),
        (0, 2) => (Some("Shelf>New".into()), None),
        (3, 2) if earlier => (None, Some("Shelf".into())),
        (_, 2) => (None, None),
        (_, 1) => (if earlier && !matches!(home, 1 | 3 | 5) { Some(stays.clone()) } else { None }, Some(stays.clone())),
        (1 | 3 | 5, _) => (Some("loose".into()), Some(stays.clone())),
        _ => (Some(stays.clone()), Some(stays.clone())),
    };
    let plain = |at: &str| at.replace("Team>", "Case>");
    let meets = |found: &[(String, usize)], want: &Option<String>| want.as_ref().is_none_or(|want| found.iter().all(|(at, _)| plain(at) == *want));
    let missing = |found: &[(String, usize)]| found.iter().filter(|(at, _)| at == "MISSING").count();
    let verdict = if !ready { "NOT REACHED start" } else if !done { "NOT REACHED steps" } else if !joined { "NOT REACHED joining" } else if !in_time { "TIMES NOT IN ORDER" }
        else if missing(&p_is) == 3 || missing(&p_again) == 3 { "LOST PAGE" } else if p_is.iter().chain(&p_again).chain(&x_is).any(|(_, n)| *n > 1) { "DOUBLED" } else if !alike(&end) { "DIFFERENT" } else if !alike(&again) { "DIFFERENT AFTER A RESTART" }
        else if missing(&p_is) > 0 { "P ONLY ON SOME" } else if !meets(&x_is, &want_x) || !meets(&p_is, &want_p) || (second && y_is.iter().any(|(at, _)| at != "Shelf")) { "NOT AS EXPECTED" } else if again != end { "CHANGED BY A RESTART" } else if double > 0 { "LOOSE AND IN A FOLDER" } else if want_p.is_none() { "no expectation" } else { "right" };
    let name = |d: usize| ["A", "B", "C"][d];
    let said = |want: &Option<String>| want.clone().unwrap_or("-".into());
    (format!("{verdict} | {} | {}{} | {} {} | P {} | {} rejoins, {} | {} does it | X at {own_at:?}, other at {other_at:?} | X {} , expected {} | P {} , expected {} | after a restart P {} | Y {} | loose and in a folder at once: {double} | had {mine} | {}{told}", KIND[kind].replace("page and renamed Outer", "page and renamed the other folder"), HOMES[home], if second { ", then Y into Shelf" } else { "" }, MEANWHILE[what], if what == 0 { "" } else if earlier { "EARLIER" } else { "LATER" }, if loaded { "loaded" } else { "not loaded" }, name(d), if off { "while OFF" } else { "just before turning off" }, name(e), names(&x_is).join("/"), said(&want_x), names(&p_is).join("/"), said(&want_p), names(&p_again).join("/"), names(&y_is).join("/"), end.join(" / ")), !matches!(verdict, "right" | "no expectation") && !verdict.starts_with("NOT REACHED"))
}

#[test]
fn fresh_table() {
    use rayon::prelude::*;
    let mut ways: Vec<FreshWay> = Vec::new();
    for kind in 0..3 { for home in 0..HOMES.len() { for what in 0..MEANWHILE.len() { for earlier in [false, true] { for second in [false, true] { for loaded in [false, true] { for off in [false, true] { for d in 0..3 { for e in 0..3 {
        if d == e || (what == 0 && (earlier || e != (d + 1) % 3)) || (second && (what != 2 || earlier || home > 1)) { continue; }
        ways.push((kind, home, what, earlier, second, loaded, off, d, e));
    } } } } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| (*w, std::panic::catch_unwind(|| fresh_row(*w, false)).unwrap_or_else(|_| (format!("PANIC | {} | {w:?}", KIND[w.0]), false)))).collect();
    println!("CASE sum {} fresh rows", rows.len());
    for (_, (row, _)) in &rows { println!("CASE fresh {row}"); }
    let mut seen = std::collections::HashSet::new();
    let picked: Vec<FreshWay> = rows.iter().filter(|(w, r)| r.1 && seen.insert((w.0.min(1), w.1, w.2, w.3, w.4, w.5))).map(|(w, _)| *w).take(24).collect();
    for row in picked.par_iter().map(|w| std::panic::catch_unwind(|| fresh_row(*w, true).0).unwrap_or("PANIC".into())).collect::<Vec<_>>() { println!("CASE odd {row}"); }
}

const ROUTE: [&str; 3] = ["sync off, then the move, then on", "the move, then sync off and on", "only offline, never left"];

fn double_row(kind: usize, route: usize, top: bool, d: usize, e: usize) -> String {
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(kind, false, 0);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    let mut names: Vec<String> = Vec::new();
    let mut tabs = |rig: &Rig| (0..3).map(|c| {
        let s = rig.m[c].store.snapshot();
        let mut short = |id: &str| { let at = names.iter().position(|n| n == id).unwrap_or_else(|| { names.push(id.to_owned()); names.len() - 1 }); format!("i{at}") };
        let all: Vec<String> = s.tabs.values().filter(|t| t.profile_id == rig.p[c] && (t.url == SPOTS[3] || t.pin_home() == SPOTS[3])).map(|t| {
            let folder = s.group_of(t.id.as_str()).map(|g| g.name.clone());
            let what = match (&t.pin, folder) { (_, Some(folder)) => format!("in {folder}"), (Some(p), None) if p.is_tile() => "Top App".into(), (Some(_), None) => "loose pin".into(), _ => "ordinary tab".into() };
            let key = t.pin_key.as_ref().map_or("own id".to_owned(), |k| short(k));
            format!("{} ({what}, key {key}, {})", short(t.id.as_str()), if t.page.has_page() { "loaded" } else if t.page.is_asleep() { "asleep" } else { "idle" })
        }).collect();
        format!("{} [{}]", ["A", "B", "C"][c], all.join(" + "))
    }).collect::<Vec<_>>().join(" ");
    let count = |rig: &Rig| (0..3).map(|c| { let s = rig.m[c].store.snapshot(); s.tabs.values().filter(|t| t.profile_id == rig.p[c] && (t.url == SPOTS[3] || t.pin_home() == SPOTS[3])).count() }).collect::<Vec<_>>();
    let start = tabs(&rig);
    let others: Vec<usize> = (0..3).filter(|n| *n != d).collect();
    let mv = |rig: &Rig| if top { rig.find(d, SPOTS[3]).is_some_and(|tab| { rig.act(d, Action::SetPin { tab, pin: Some(TabPin::TILE) }); true }) } else { into(rig, d, 3, &["Shelf"]) };
    if route == 0 { rig.m[d].engine.stop(false); }
    let removed = rig.unpin(e, SPOTS[3]);
    turns(&rig, 4, &others);
    let gone = tabs(&rig);
    let moved = mv(&rig);
    if route == 1 { rig.m[d].engine.stop(false); }
    if route < 2 { let _ = rig.m[d].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[(d + 1) % 3].words()); }
    turns(&rig, 14, &[2, 1, 0]);
    let (after, first) = (tabs(&rig), count(&rig));
    turns(&rig, 12, &[2, 1, 0]);
    let more = count(&rig);
    for c in 0..3 { rig.restart(c); }
    turns(&rig, 8, &[2, 1, 0]);
    let (last, end) = (count(&rig), tabs(&rig));
    let record = {
        let mut out = Vec::new();
        let engine = rig.m[e].engine.inner.lock();
        for scope in engine.scopes.values() { for (k, r) in &scope.records { if let Some(key) = k.strip_prefix("pin:t:") { if r.v.get("u").and_then(|u| u.as_str()) == Some(SPOTS[3]) || names.iter().any(|n| n == key) {
            let at = names.iter().position(|n| n == key).map_or("another id".to_owned(), |n| format!("i{n}"));
            out.push(format!("{at}: {}", if r.v.is_null() { "REMOVED".into() } else if r.v.get("g").is_some_and(|g| !g.is_null()) { "in a folder".to_owned() } else { "loose".into() }));
        } } } }
        out.sort(); out.join(", ")
    };
    let is_back = (0..3).all(|c| rig.find(c, SPOTS[3]).is_some());
    let verdict = if !removed || !moved { "NOT REACHED" } else if first.iter().any(|n| *n > 1) { "TWICE" } else if is_back { "once" } else { "pin stays removed" };
    let name = |c: usize| ["A", "B", "C"][c];
    format!("{verdict} | {} | {} | {} moves X {}, {} removed it earlier | count {first:?}, after 12 more syncs {more:?}, after a restart {last:?} | START {start} | REMOVED {gone} | END {after} | AFTER A RESTART {end} | shared X {record}", if kind == 3 { "plain start, A and B had X before syncing" } else { KIND[kind] }, ROUTE[route], name(d), if top { "to the Top Apps" } else { "into Shelf" }, name(e))
}

#[test]
fn double_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for kind in 0..4 { for route in 0..3 { for top in [false, true] { for d in 0..3 { for e in 0..3 { if d != e { ways.push((kind, route, top, d, e)); } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| std::panic::catch_unwind(|| double_row(w.0, w.1, w.2, w.3, w.4)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect();
    for row in rows { println!("CASE double {row}"); }
}

const AFTERWARDS: [&str; 8] = ["nobody does anything", "B pins the tab again as a row", "B puts the tab into the folder", "B makes the tab a Top App", "A pins the page anew", "C pins the page anew", "B opens the page in a new tab and pins that", "B moves on to another page in the tab"];
const THEN: [&str; 4] = ["only syncing", "all restart", "B turns sync off and on", "B opens and closes a window"];

type KeyWay = (usize, usize, usize, usize, usize, bool);

fn key_row(way: KeyWay) -> String {
    let (had, windows, what, then, who, loaded) = way;
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(if had == 1 { 3 } else { 0 }, false, 0);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    let x = SPOTS[3];
    let all_x = |rig: &Rig, c: usize| -> Vec<ardia_state::TabId> { let s = rig.m[c].store.snapshot(); s.tabs.values().filter(|t| t.profile_id == rig.p[c] && (t.url == x || t.pin_home() == x)).map(|t| t.id.clone()).collect() };
    if windows > 0 {
        open_win(&rig.m[1].store, &rig.p[1], Some("https://second.example/"));
        turns(&rig, 4, &[2, 1, 0]);
    }
    for tab in all_x(&rig, 1) {
        let _ = rig.m[1].store.edit(|s| { let mut next = s.clone(); if let Some(t) = std::sync::Arc::make_mut(&mut next.tabs).get_mut(&tab) { std::sync::Arc::make_mut(t).page = if loaded { ardia_state::model::TabPage::LOADED } else { ardia_state::model::TabPage::ASLEEP }; } Some((next, ())) });
        if windows == 2 { rig.act(1, Action::ActivateTab { tab: tab.clone() }); }
    }
    let mut names: Vec<String> = Vec::new();
    let mut tell = |rig: &Rig| (0..3).map(|c| {
        let s = rig.m[c].store.snapshot();
        let mut short = |id: &str| { let at = names.iter().position(|n| n == id).unwrap_or_else(|| { names.push(id.to_owned()); names.len() - 1 }); format!("i{at}") };
        let all: Vec<String> = all_x(rig, c).iter().map(|id| {
            let t = &s.tabs[id];
            let what = match (&t.pin, s.group_of(id.as_str())) { (_, Some(g)) => format!("in {}", g.name), (Some(p), None) if p.is_tile() => "Top App".into(), (Some(_), None) => "loose pin".into(), _ => "ordinary tab".to_owned() };
            let key = t.pin_key.as_ref().map_or("own id".to_owned(), |k| short(k));
            format!("{} ({what}, key {key}, window {})", short(id.as_str()), s.windows.keys().position(|w| *w == t.window_id).map_or(9, |n| n + 1))
        }).collect();
        format!("{} [{}]", ["A", "B", "C"][c], all.join(" + "))
    }).collect::<Vec<_>>().join(" ");
    let pins = |rig: &Rig, c: usize| pins_at(rig, c, x);
    let ordinary = |rig: &Rig, c: usize| { let s = rig.m[c].store.snapshot(); let members = crate::adapters::pinned::pinned_members(&s); all_x(rig, c).iter().filter(|id| s.tabs[*id].pin.is_none() && !members.contains(*id)).count() };
    let start = tell(&rig);
    let e = who;
    let removed = rig.unpin(e, x);
    turns(&rig, 6, &[2, 1, 0]);
    let gone = tell(&rig);
    let clean = (0..3).all(|c| pins(&rig, c) == 0);
    let left = all_x(&rig, 1).first().cloned();
    let fresh_pin = |rig: &Rig, c: usize| {
        let Some(window) = rig.windows(c).first().cloned() else { return false };
        let Some(tab) = rig.m[c].store.dispatch(Action::NewTab { window, tab: NewTab { url: Some(x.into()), background: true, ..NewTab::default() } }).ok().and_then(|made| made.tab) else { return false };
        rig.act(c, Action::SetPin { tab, pin: Some(TabPin::Row) });
        pins(rig, c) == 1
    };
    let acted = match (what, &left) {
        (0, _) => true,
        (1, Some(tab)) => { rig.act(1, Action::SetPin { tab: tab.clone(), pin: Some(TabPin::Row) }); pins(&rig, 1) == 1 }
        (2, Some(tab)) => group_named(&rig, 1, &["Shelf"]).is_some_and(|group| { rig.act(1, Action::DropIntoGroup { group, tabs: vec![tab.clone()] }); pins(&rig, 1) == 1 }),
        (3, Some(tab)) => { rig.act(1, Action::SetPin { tab: tab.clone(), pin: Some(TabPin::TILE) }); pins(&rig, 1) == 1 }
        (4, _) => fresh_pin(&rig, 0),
        (5, _) => fresh_pin(&rig, 2),
        (6, _) => fresh_pin(&rig, 1),
        (7, Some(tab)) => goes_to(&rig, 1, tab, "https://elsewhere.example/"),
        _ => false,
    };
    turns(&rig, 8, &[2, 1, 0]);
    let middle = tell(&rig);
    match then {
        1 => for c in 0..3 { rig.restart(c); },
        2 => { rig.m[1].engine.stop(false); turns(&rig, 2, &[2, 0]); let _ = rig.m[1].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[0].words()); }
        3 => { let window = open_win(&rig.m[1].store, &rig.p[1], Some("https://short.example/")); turns(&rig, 2, &[2, 1, 0]); rig.act(1, Action::CloseWindow { window }); }
        _ => {}
    }
    turns(&rig, 14, &[2, 1, 0]);
    let end = tell(&rig);
    let want = usize::from((1..=6).contains(&what));
    let counts: Vec<usize> = (0..3).map(|c| pins(&rig, c)).collect();
    let loose: Vec<usize> = (0..3).map(|c| ordinary(&rig, c)).collect();
    let double: usize = (0..3).map(|c| both_at_once(&rig, c)).sum();
    let verdict = if !removed || !clean { "NOT REACHED removal" } else if !acted { if left.is_none() { "no tab left on B" } else { "NOT REACHED action" } } else if counts.iter().any(|n| *n > 1) { "TWO PINS" } else if want == 0 && counts.iter().any(|n| *n > 0) { "CAME BACK" } else if counts.iter().any(|n| *n != want) { "PIN MISSING" } else if double > 0 { "LOOSE AND IN A FOLDER" } else if want == 1 && loose.iter().any(|n| *n > 0) { "pin and an ordinary tab" } else { "right" };
    format!("{verdict} | {} | {} | {} removes X | {} | {} | then {} | START {start} | REMOVED {gone} | AFTER IT {middle} | END {end}", ["only A had X before", "A and B had X before"][had], ["B has one window", "B has two windows", "B has two windows, X in front"][windows], ["A", "B", "C"][who], if loaded { "loaded on B" } else { "not loaded on B" }, AFTERWARDS[what], THEN[then])
}

#[test]
fn key_table() {
    use rayon::prelude::*;
    let mut ways: Vec<KeyWay> = Vec::new();
    for had in 0..2 { for windows in 0..3 { for what in 0..AFTERWARDS.len() { for then in 0..THEN.len() { for who in 0..3 { for loaded in [true, false] { ways.push((had, windows, what, then, who, loaded)); } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| std::panic::catch_unwind(|| key_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect();
    println!("CASE sum {} key rows", rows.len());
    for row in rows { println!("CASE key {row}"); }
}

const MEANTIME: [&str; 4] = ["stays on X", "moves on to another page in it", "moves on and puts it into a split", "closes it"];

fn goes_to(rig: &Rig, c: usize, tab: &TabId, url: &str) -> bool {
    let update = ardia_state::actions::PageUpdate { url: Some(url.into()), title: Some("Elsewhere".into()), ..Default::default() };
    rig.m[c].store.dispatch(Action::UpdatePage { tab: tab.clone(), update }).is_ok() && rig.m[c].store.snapshot().tabs[tab].url == url
}

fn away_row(had: usize, route: usize, top: bool, meantime: usize, asleep: bool, d: usize, e: usize) -> String {
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(if had == 1 { 3 } else { 0 }, false, 0);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    let b = 3 - d - e;
    let x = SPOTS[3];
    let elsewhere = "https://elsewhere.example/";
    let page = |rig: &Rig, tab: &TabId, loaded: bool| { let _ = rig.m[b].store.edit(|s| { let mut next = s.clone(); if let Some(t) = std::sync::Arc::make_mut(&mut next.tabs).get_mut(tab) { std::sync::Arc::make_mut(t).page = if loaded { ardia_state::model::TabPage::LOADED } else { ardia_state::model::TabPage::ASLEEP }; } Some((next, ())) }); };
    let Some(tab) = rig.find(b, x) else { return "NOT REACHED no tab".into() };
    page(&rig, &tab, true);
    let tell = |rig: &Rig| {
        let s = rig.m[b].store.snapshot();
        let all: Vec<String> = s.tabs.values().filter(|t| t.profile_id == rig.p[b] && (t.id == tab || t.url == x || t.url == elsewhere || t.pin_home() == x)).map(|t| {
            let what = match (&t.pin, s.group_of(t.id.as_str())) { (_, Some(g)) => format!("in {}", g.name), (Some(p), None) if p.is_tile() => "Top App".into(), (Some(_), None) => "loose pin".into(), _ => "ordinary tab".to_owned() };
            let on = if t.url == x { "X".to_owned() } else if t.url == elsewhere { "ELSEWHERE".to_owned() } else { t.url.clone() };
            format!("{} shows {on}, {what}, goes home to {}, {}", if t.id == tab { "the old tab" } else { "a new tab" }, if t.pin.is_none() && s.group_of(t.id.as_str()).is_none() { "-" } else if t.pin_home() == x { "X" } else { "SOMETHING ELSE" }, if t.page.has_page() { "loaded" } else { "not loaded" })
        }).collect();
        format!("[{}]", all.join(" + "))
    };
    let others: Vec<usize> = (0..3).filter(|n| *n != d).collect();
    if route == 0 { rig.m[d].engine.stop(false); }
    let removed = rig.unpin(e, x);
    turns(&rig, 4, &others);
    if !rig.m[b].store.snapshot().tabs.contains_key(&tab) { return "NOT REACHED tab was closed".into(); }
    let mut did = true;
    if meantime == 3 { rig.act(b, Action::CloseTabs { tabs: vec![tab.clone()], last_closes_window: false }); did = !rig.m[b].store.snapshot().tabs.contains_key(&tab); }
    if meantime == 1 || meantime == 2 { did = goes_to(&rig, b, &tab, elsewhere); }
    if meantime == 2 {
        let window = rig.m[b].store.snapshot().tabs[&tab].window_id.clone();
        let other = rig.m[b].store.dispatch(Action::NewTab { window, tab: NewTab { url: Some("https://beside.example/".into()), background: true, ..NewTab::default() } }).ok().and_then(|made| made.tab);
        did &= other.is_some_and(|other| rig.m[b].store.dispatch(Action::SplitTabs { tabs: vec![tab.clone(), other], orientation: Default::default() }).is_ok());
    }
    if meantime != 3 && asleep { page(&rig, &tab, false); }
    turns(&rig, 3, &others);
    let before = tell(&rig);
    let moved = if top { rig.find(d, x).is_some_and(|t| { rig.act(d, Action::SetPin { tab: t, pin: Some(TabPin::TILE) }); true }) } else { into(&rig, d, 3, &["Shelf"]) };
    if route == 0 { let _ = rig.m[d].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[(d + 1) % 3].words()); }
    turns(&rig, 14, &[2, 1, 0]);
    let after = tell(&rig);
    for c in 0..3 { rig.restart(c); }
    turns(&rig, 6, &[2, 1, 0]);
    let end = tell(&rig);
    let s = rig.m[b].store.snapshot();
    let shows = s.tabs.values().filter(|t| t.profile_id == rig.p[b] && t.url == elsewhere).count();
    let is_back = (0..3).all(|c| pins_at(&rig, c, x) == 1);
    let own_pin = s.tabs.values().any(|t| t.url == elsewhere && (t.pin.is_some() || s.group_of(t.id.as_str()).is_some_and(|g| g.pinned)));
    let verdict = if !removed || !moved || !did { "NOT REACHED".to_owned() } else if !is_back { if (0..3).all(|c| pins_at(&rig, c, x) == 0) { "pin stays removed".into() } else { "PIN ONLY ON SOME".into() } } else if matches!(meantime, 1 | 2) { if shows == 0 { "PAGE GONE from B".into() } else if own_pin { "tab taken over, page still shown".into() } else { "tab left alone".into() } } else { format!("X {} times on B", s.tabs.values().filter(|t| t.profile_id == rig.p[b] && (t.url == x || t.pin_home() == x)).count()) };
    let name = |c: usize| ["A", "B", "C"][c];
    format!("{verdict} | {} | {} | the third computer {} {} | {} | {} removes X, {} moves it {} | BEFORE {before} | AFTER {after} | AFTER A RESTART {end}", ["only A had X before", "A and B had X before"][had], ["sync off and on", "only offline"][route], name(b), MEANTIME[meantime], if asleep { "tab asleep" } else { "tab loaded" }, name(e), name(d), if top { "to the Top Apps" } else { "into Shelf" })
}

#[test]
fn away_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for had in 0..2 { for route in 0..2 { for top in [false, true] { for meantime in 0..4 { for asleep in [false, true] { for d in 0..3 { for e in 0..3 { if d != e { ways.push((had, route, top, meantime, asleep, d, e)); } } } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| std::panic::catch_unwind(|| away_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect();
    println!("CASE sum {} away rows", rows.len());
    for row in rows { println!("CASE away {row}"); }
}

const SHOWN: [(&str, &str, &str); 17] = [
    ("the pin's page", "", ""),
    ("same site, another page", "", "https://p3.example/inbox"),
    ("another site", "", "https://elsewhere.example/page"),
    ("EDGE www.", "", "https://www.p3.example/"),
    ("EDGE http instead of https", "", "http://p3.example/"),
    ("EDGE subdomain below", "", "https://docs.p3.example/"),
    ("EDGE sister subdomain", "https://mail.corp.example/", "https://docs.corp.example/"),
    ("EDGE another site under co.uk", "https://one.co.uk/", "https://two.co.uk/"),
    ("EDGE the same number, another port", "http://127.0.0.1:8001/", "http://127.0.0.1:8002/"),
    ("EDGE New Tab", "", "ardia://newtab"),
    ("EDGE same page with a hash", "", "https://p3.example/#part"),
    ("EDGE empty page", "", "about:blank"),
    ("EDGE slash missing at the end", "https://p3.example/list/", "https://p3.example/list"),
    ("EDGE another ?query", "", "https://p3.example/?view=week"),
    ("EDGE www. and http together", "", "http://www.p3.example/"),
    ("EDGE New Tab pin, the tab has its other address", "ardia://newtab", "chrome://newtab"),
    ("EDGE capital letters in the host", "", "https://P3.example/"),
];

type SiteWay = (usize, usize, usize, bool, bool, bool, usize, usize);

fn site_row(way: SiteWay) -> String {
    let (had, shown, route, remover, loaded, front, d, e) = way;
    let (label, moved_home, address) = SHOWN[shown];
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(if had == 1 { 3 } else { 0 }, false, 0);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    let b = if remover { e } else { 3 - d - e };
    let mut x = SPOTS[3].to_owned();
    if !moved_home.is_empty() {
        for c in 0..3 { let Some(tab) = rig.find(c, &x) else { return "NOT REACHED pin".into() }; goes_to(&rig, c, &tab, moved_home); }
        let Some(tab) = rig.find(0, &x) else { return "NOT REACHED pin".into() };
        rig.act(0, Action::SetPinnedUrl { tab, url: Some(moved_home.into()) });
        turns(&rig, 8, &[2, 1, 0]);
        x = moved_home.to_owned();
    }
    let address = if address.is_empty() { x.clone() } else { address.to_owned() };
    let Some(tab) = rig.find(b, &x) else { return format!("NOT REACHED start | {label}") };
    let set = |rig: &Rig, loaded: bool| { let _ = rig.m[b].store.edit(|s| { let mut next = s.clone(); if let Some(t) = std::sync::Arc::make_mut(&mut next.tabs).get_mut(&tab) { std::sync::Arc::make_mut(t).page = if loaded { ardia_state::model::TabPage::LOADED } else { ardia_state::model::TabPage::ASLEEP }; } Some((next, ())) }); };
    set(&rig, true);
    let own_id = { let s = rig.m[b].store.snapshot(); s.tabs[&tab].pin_key() == tab.as_str() };
    let others: Vec<usize> = (0..3).filter(|n| *n != d).collect();
    if route != 2 { rig.m[d].engine.stop(false); }
    let removed = rig.unpin(e, &x);
    turns(&rig, 4, &others);
    if !rig.m[b].store.snapshot().tabs.contains_key(&tab) { return format!("NOT REACHED tab was closed | {label}"); }
    let mut did = address == x || goes_to(&rig, b, &tab, &address);
    let current = |rig: &Rig| { let s = rig.m[b].store.snapshot(); let w = s.tabs[&tab].window_id.clone(); s.windows[&w].active_tab_ids.values().any(|a| *a == tab) };
    if front { rig.act(b, Action::ActivateTab { tab: tab.clone() }); } else if current(&rig) {
        let s = rig.m[b].store.snapshot(); let w = s.tabs[&tab].window_id.clone();
        let _ = rig.m[b].store.dispatch(Action::NewTab { window: w, tab: NewTab { url: Some("https://front.example/".into()), ..NewTab::default() } });
    }
    did &= current(&rig) == front;
    set(&rig, loaded);
    turns(&rig, 3, &others);
    did &= rig.m[b].store.snapshot().tabs.get(&tab).is_some_and(|t| t.url == address && t.pin.is_none() && t.page.has_page() == loaded);
    let moved = if route == 3 { rig.find(d, &x).is_some_and(|t| { rig.act(d, Action::SetPin { tab: t.clone(), pin: Some(TabPin::TILE) }); rig.act(d, Action::SetPin { tab: t, pin: Some(TabPin::Row) }); true }) } else if route == 1 { rig.find(d, &x).is_some_and(|t| { rig.act(d, Action::SetPin { tab: t, pin: Some(TabPin::TILE) }); true }) } else {
        let (Some(t), Some(group)) = (rig.find(d, &x), group_named(&rig, d, &["Shelf"])) else { return format!("NOT REACHED move | {label}") };
        rig.act(d, Action::DropIntoGroup { group, tabs: vec![t] });
        true
    };
    if route != 2 { let _ = rig.m[d].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[(d + 1) % 3].words()); }
    turns(&rig, 14, &[2, 1, 0]);
    let look = |rig: &Rig| {
        let s = rig.m[b].store.snapshot();
        let members = crate::adapters::pinned::pinned_members(&s);
        let is_pin = |t: &ardia_state::tabs::Tab| t.pin.is_some() || members.contains(&t.id);
        let pins: Vec<_> = s.tabs.values().filter(|t| t.profile_id == rig.p[b] && is_pin(t) && (t.pin_home() == x || t.id == tab || t.url == x)).collect();
        let old = s.tabs.get(&tab);
        let still = s.tabs.values().any(|t| t.profile_id == rig.p[b] && (t.url == address || (ardia_state::actions::same_address(&x, &address) && ardia_state::actions::same_address(&t.url, &x))));
        let what = match old { None => "the old tab is gone".to_owned(), Some(t) => format!("the old tab {} and shows {}{}", if is_pin(t) { "is the pin" } else { "is an ordinary tab" }, if t.url == address { "ITS PAGE".to_owned() } else if t.url == x { "the pin's page".to_owned() } else { t.url.clone() }, if is_pin(t) && t.pin_home() != x { format!(", home {}", t.pin_home()) } else { String::new() }) };
        (still, old.is_some_and(|t| is_pin(t)), pins.len(), what)
    };
    let (still, is_pin, count, what) = look(&rig);
    let elsewhere: Vec<String> = (0..3).filter(|c| *c != b).map(|c| { let s = rig.m[c].store.snapshot(); let members = crate::adapters::pinned::pinned_members(&s); let found: Vec<String> = s.tabs.values().filter(|t| t.profile_id == rig.p[c] && (t.pin.is_some() || members.contains(&t.id)) && (t.pin_home() == x || t.url == x || t.url == address)).map(|t| if t.url == x && t.pin_home() == x { "pin as it was".to_owned() } else { format!("pin shows {} home {}", t.url, t.pin_home()) }).collect(); if found.is_empty() { "NO PIN".into() } else { found.join("+") } }).collect();
    turns(&rig, 10, &[2, 1, 0]);
    let more = look(&rig);
    for c in 0..3 { rig.restart(c); }
    turns(&rig, 6, &[2, 1, 0]);
    let again = look(&rig);
    let back = count > 0 && !elsewhere.iter().any(|e| e == "NO PIN");
    let same = ardia_state::actions::same_address(&x, &address);
    let copies = { let s = rig.m[b].store.snapshot(); s.tabs.values().filter(|t| t.profile_id == rig.p[b] && (t.url == address || t.pin_home() == x)).count() };
    let spread = |rig: &Rig| !same && (0..3).filter(|c| *c != b).any(|c| { let s = rig.m[c].store.snapshot(); let members = crate::adapters::pinned::pinned_members(&s); s.tabs.values().any(|t| (t.pin.is_some() || members.contains(&t.id)) && (t.url == address || t.pin_home() == address)) });
    let spreads = spread(&rig);
    if let Some(t) = rig.find(d, &x) { rig.act(d, Action::RenameTab { tab: t, title: Some("Another name".into()) }); }
    turns(&rig, 8, &[2, 1, 0]);
    let changed = look(&rig);
    let spreads = spreads || spread(&rig);
    let right = if same { is_pin && count == 1 && copies == 1 } else { !is_pin && count == 1 && still };
    let verdict = if !removed || !did || !moved { "NOT REACHED" } else if !back { "pin not back" } else if !still { "PAGE LOST" } else if !more.0 || !again.0 || !changed.0 { "PAGE LOST LATER" } else if spreads { "PAGE ON ANOTHER COMPUTER" } else if count > 1 || more.2 > 1 || again.2 > 1 { "TWO PINS" } else if !right && same && count == 1 { "known: there twice" } else if !right { "NOT AS EXPECTED" } else if (more.1, &more.3) != (is_pin, &what) { "CHANGES LATER" } else { "right" };
    let name = |c: usize| ["A", "B", "C"][c];
    format!("{verdict} | {label}{} | {} | {} | {} | {} | {} | {what} | the others: {} | after a restart {} | {} removes, {} moves, tab on {} | {}", if same { " (same page for Ardia)" } else { "" }, if own_id { "id is the key" } else { "own id, old key" }, if remover { "on the computer that removed it" } else { "on the third computer" }, if loaded { "loaded" } else { "NOT loaded" }, if front { "in front" } else { "behind" }, ["off and on, into Shelf", "off and on, Top App", "offline, into Shelf", "off and on, loose"][route], elsewhere.join(" / "), again.3, name(e), name(d), name(b), ["only A had X before", "A and B had X before"][had])
}

#[test]
fn site_table() {
    use rayon::prelude::*;
    let mut ways: Vec<SiteWay> = Vec::new();
    for had in 0..2 { for shown in 0..SHOWN.len() { for route in 0..4 { for remover in [false, true] { for loaded in [false, true] { for front in [false, true] { for d in 0..3 { for e in 0..3 { if d != e && (shown < 3 || route == 0 || (route == 3 && had == 1)) { ways.push((had, shown, route, remover, loaded, front, d, e)); } } } } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| std::panic::catch_unwind(|| site_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect();
    println!("CASE sum {} site rows", rows.len());
    for row in rows { println!("CASE site {row}"); }
}

const VISIT: [(&str, &str, &str); 5] = [
    ("everyday, docs.example and docs.example/plan-2027", "https://docs.example/", "https://docs.example/plan-2027"),
    ("redirect, mail.example shows mail.example/inbox all along", "https://mail.example/", "https://mail.example/inbox"),
    ("the pin's page with #part", "https://docs.example/", "https://docs.example/#part"),
    ("the pin's own page", "https://docs.example/", "https://docs.example/"),
    ("another site", "https://docs.example/", "https://elsewhere.example/page"),
];
const LATER_ON: [&str; 8] = ["10 more syncs", "restart, then in front", "in front and loaded", "asleep, then woken", "asleep, another computer renames the pin", "asleep, another computer moves the pin", "window closed and opened again", "B turns sync off and on"];

fn later_row(visit: usize, later: usize, route: usize, control: bool, loaded: bool, had: usize, d: usize, e: usize) -> String {
    let (label, home, address) = VISIT[visit];
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(if had == 1 { 3 } else { 0 }, false, 0);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    let b = 3 - d - e;
    for c in 0..3 { let Some(tab) = rig.find(c, SPOTS[3]) else { return "NOT REACHED pin".into() }; goes_to(&rig, c, &tab, home); }
    let Some(first) = rig.find(0, SPOTS[3]) else { return "NOT REACHED pin".into() };
    rig.act(0, Action::SetPinnedUrl { tab: first, url: Some(home.into()) });
    turns(&rig, 8, &[2, 1, 0]);
    let Some(tab) = rig.find(b, home) else { return format!("NOT REACHED start | {label}") };
    let set = |rig: &Rig, loaded: bool| { let _ = rig.m[b].store.edit(|s| { let mut next = s.clone(); if let Some(t) = std::sync::Arc::make_mut(&mut next.tabs).get_mut(&tab) { std::sync::Arc::make_mut(t).page = if loaded { ardia_state::model::TabPage::LOADED } else { ardia_state::model::TabPage::ASLEEP }; } Some((next, ())) }); };
    set(&rig, true);
    let others: Vec<usize> = (0..3).filter(|n| *n != d).collect();
    let mut did = visit != 1 || goes_to(&rig, b, &tab, address);
    if visit == 1 { turns(&rig, 4, &[2, 1, 0]); }
    if !control {
        rig.m[d].engine.stop(false);
        did &= rig.find(e, home).is_some_and(|t| { let member = rig.m[e].store.snapshot().group_of(t.as_str()).is_some(); rig.act(e, if member { Action::RemoveFromGroups { tabs: vec![t] } } else { Action::SetPin { tab: t, pin: None } }); true });
        turns(&rig, 4, &others);
        did &= rig.m[b].store.snapshot().tabs.get(&tab).is_some_and(|t| t.pin.is_none());
    }
    if !did { return format!("NOT REACHED removal | {label}"); }
    if visit != 1 && visit != 3 { did &= goes_to(&rig, b, &tab, address); }
    set(&rig, loaded);
    let back = |rig: &Rig, c: usize| {
        let Some(t) = rig.find(c, home) else { return false };
        if route == 1 { rig.act(c, Action::SetPin { tab: t, pin: Some(TabPin::TILE) }); return true; }
        group_named(rig, c, &["Shelf"]).is_some_and(|group| { rig.act(c, Action::DropIntoGroup { group, tabs: vec![t] }); true })
    };
    did &= back(&rig, d);
    if !control { let _ = rig.m[d].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[e].words()); }
    turns(&rig, 14, &[2, 1, 0]);
    let look = |rig: &Rig| {
        let s = rig.m[b].store.snapshot();
        let members = crate::adapters::pinned::pinned_members(&s);
        let is_pin = |t: &ardia_state::tabs::Tab| t.pin.is_some() || members.contains(&t.id);
        let short = |url: &str| url.replace("https://", "");
        let mut all: Vec<String> = s.tabs.values().filter(|t| t.profile_id == rig.p[b] && (t.id == tab || t.url == address || t.pin_home() == home)).map(|t| format!("{} {} shows {}{}, {}", if t.id == tab { "old tab" } else { "other tab" }, if is_pin(t) { "is the pin," } else { "is ordinary," }, short(&t.url), if is_pin(t) { format!(", home {}", short(t.pin_home())) } else { String::new() }, if t.page.has_page() { "loaded" } else if t.page.is_asleep() { "asleep" } else { "idle" })).collect();
        all.sort();
        let aside = s.persisted.parked_pins.get(&rig.p[b]).into_iter().flat_map(|k| &k.tabs).any(|t| t.snapshot.url == address);
        (aside || s.tabs.values().any(|t| t.profile_id == rig.p[b] && t.url == address), s.tabs.values().filter(|t| t.profile_id == rig.p[b] && is_pin(t) && t.pin_home() == home).count(), s.tabs.get(&tab).is_some_and(|t| is_pin(t)), all.join(" + "))
    };
    let now = look(&rig);
    turns(&rig, 10, &[2, 1, 0]);
    let ten = look(&rig);
    let shown = |rig: &Rig| { let s = rig.m[b].store.snapshot(); if s.tabs.contains_key(&tab) { Some(tab.clone()) } else { rig.find(b, home) } };
    let mut worked = true;
    match later {
        1 => { for c in 0..3 { rig.restart(c); } turns(&rig, 4, &[2, 1, 0]); if let Some(t) = shown(&rig) { rig.act(b, Action::ActivateTab { tab: t }); } }
        2 => { if let Some(t) = shown(&rig) { rig.act(b, Action::ActivateTab { tab: t }); } set(&rig, true); }
        3 => { set(&rig, true); worked = rig.m[b].store.dispatch(Action::SleepTabs { tabs: vec![tab.clone()] }).is_ok(); turns(&rig, 4, &[2, 1, 0]); if let Some(t) = shown(&rig) { rig.act(b, Action::ActivateTab { tab: t }); } }
        4 => { set(&rig, false); worked = rig.find(e, home).is_some_and(|t| { rig.act(e, Action::RenameTab { tab: t, title: Some("Another name".into()) }); true }); }
        5 => { set(&rig, false); worked = rig.find(e, home).is_some_and(|t| { let member = rig.m[e].store.snapshot().group_of(t.as_str()).is_some(); if member { rig.act(e, Action::RemoveFromGroups { tabs: vec![t.clone()] }); } rig.act(e, Action::SetPin { tab: t, pin: Some(TabPin::Row) }); true }); }
        6 => { rig.hide(b); turns(&rig, 4, &[2, 1, 0]); rig.show(b); }
        7 => { rig.m[b].engine.stop(false); turns(&rig, 2, &others.iter().copied().filter(|c| *c != b).chain([d]).collect::<Vec<_>>()); let _ = rig.m[b].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[d].words()); }
        _ => {}
    }
    turns(&rig, 10, &[2, 1, 0]);
    let end = look(&rig);
    let listed = {
        let doc = rig.m[b].store.snapshot().to_session_value();
        ["closedTabs", "closedWindows", "closedGroups", "cleanedTabs"].iter().any(|list| doc.get(*list).is_some_and(|l| l.to_string().contains(address)))
    };
    let same = ardia_state::actions::same_address(home, address);
    let spreads = !control && !same && (0..3).filter(|c| *c != b).any(|c| { let s = rig.m[c].store.snapshot(); let members = crate::adapters::pinned::pinned_members(&s); s.tabs.values().any(|t| (t.pin.is_some() || members.contains(&t.id)) && (t.url == address || t.pin_home() == address)) });
    let verdict = if !did || !worked { "NOT REACHED" } else if !now.0 { "PAGE LOST at once" } else if !ten.0 { "PAGE LOST after 10 syncs" } else if !end.0 && !listed { "PAGE LOST later" } else if !end.0 && later != 6 { "only in Recently Closed" } else if now.1 != 1 || (end.1 != 1 && later != 6) { "pins not one" } else if spreads { "PAGE ON ANOTHER COMPUTER" } else if !control && same && !now.2 { "known: there twice" } else if !control && now.2 != same { "wrong tab" } else if !control && visit == 1 { "known: redirect, twice" } else { "right" };
    let name = |c: usize| ["A", "B", "C"][c];
    format!("{verdict} | {label} | {} | {} | {} | {} | NOW {} | AFTER 10 SYNCS {} | LATER {}{} | {} removes, {} brings it back, tab on {} | {}", if control { "CONTROL: an ordinary pin, never removed" } else { "removed and back" }, ["into Shelf", "Top App"][route], if loaded { "loaded when it came back" } else { "not loaded when it came back" }, LATER_ON[later], now.3, ten.3, end.3, if listed { " (listed in Recently Closed)" } else { "" }, name(e), name(d), name(b), ["only A had it before", "A and B had it before"][had])
}

#[test]
fn later_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for visit in 0..VISIT.len() { for later in 0..LATER_ON.len() { for route in 0..2 { for control in [false, true] { for loaded in [false, true] { for had in 0..2 { for d in 0..3 { for e in 0..3 { if d != e { ways.push((visit, later, route, control, loaded, had, d, e)); } } } } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| std::panic::catch_unwind(|| later_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect();
    println!("CASE sum {} later rows", rows.len());
    for row in rows { println!("CASE later {row}"); }
}

const EITHER: [&str; 4] = ["the page A's pin is showing", "the pin's own address", "a third page of the site", "another site"];
const RETURNS: [&str; 3] = ["into another folder", "loose", "Top App"];

fn either_row(had: usize, shows: usize, returns: usize, loaded: bool, a_loaded: bool, d: usize, e: usize) -> String {
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(if had == 1 { 3 } else { 0 }, false, 0);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    let b = 3 - d - e;
    let (own, other) = (SPOTS[3], "https://p3.example/chapter-2");
    let address = [other, own, "https://p3.example/chapter-9", "https://elsewhere.example/page"][shows];
    if !into(&rig, 0, 3, &["Shelf"]) { return "NOT REACHED folder".into(); }
    turns(&rig, 8, &[2, 1, 0]);
    let set = |rig: &Rig, c: usize, tab: &TabId, loaded: bool| { let _ = rig.m[c].store.edit(|s| { let mut next = s.clone(); if let Some(t) = std::sync::Arc::make_mut(&mut next.tabs).get_mut(tab) { std::sync::Arc::make_mut(t).page = if loaded { ardia_state::model::TabPage::LOADED } else { ardia_state::model::TabPage::ASLEEP }; } Some((next, ())) }); };
    let (Some(on_a), Some(tab)) = (rig.find(d, own), rig.find(b, own)) else { return "NOT REACHED pin".into() };
    set(&rig, d, &on_a, true);
    set(&rig, b, &tab, true);
    if !goes_to(&rig, d, &on_a, other) { return "NOT REACHED A's page".into(); }
    set(&rig, d, &on_a, a_loaded);
    turns(&rig, 8, &[2, 1, 0]);
    let read = |rig: &Rig| {
        let s = rig.m[d].store.snapshot();
        let key = s.tabs[&on_a].pin_key().to_owned();
        let engine = rig.m[d].engine.inner.lock();
        let found = engine.scopes.values().find_map(|scope| scope.records.get(&format!("pin:t:{key}")).map(|r| r.v.get("u").and_then(|u| u.as_str()).unwrap_or("-").to_owned()));
        found.unwrap_or("none".into())
    };
    let record = read(&rig);
    let others: Vec<usize> = (0..3).filter(|n| *n != d).collect();
    rig.m[d].engine.stop(false);
    let gone = rig.find(e, own).is_some_and(|t| { rig.act(e, Action::RemoveFromGroups { tabs: vec![t] }); rig.find(e, own).is_none() });
    turns(&rig, 4, &others);
    if !gone || !rig.m[b].store.snapshot().tabs.get(&tab).is_some_and(|t| t.pin.is_none()) || rig.find(b, own).is_some() { return "NOT REACHED removal".into(); }
    if rig.m[b].store.snapshot().tabs[&tab].url != address && !goes_to(&rig, b, &tab, address) { return "NOT REACHED B's page".into(); }
    set(&rig, b, &tab, loaded);
    let Some(t) = rig.find(d, own) else { return "NOT REACHED A's pin".into() };
    match returns {
        0 => { let Some(group) = group_named(&rig, d, &["Case"]) else { return "NOT REACHED Case".into() }; rig.act(d, Action::RemoveFromGroups { tabs: vec![t.clone()] }); rig.act(d, Action::DropIntoGroup { group, tabs: vec![t] }); }
        n => { rig.act(d, Action::RemoveFromGroups { tabs: vec![t.clone()] }); rig.act(d, Action::SetPin { tab: t.clone(), pin: Some(if n == 1 { TabPin::Row } else { TabPin::TILE }) }); if rig.find(d, own).is_none() { let _ = rig.m[d].store.dispatch(Action::SetPinnedUrl { tab: t, url: Some(own.into()) }); } }
    }
    let returned = { let s = rig.m[d].store.snapshot(); s.tabs.get(&on_a).map_or("none".to_owned(), |t| if returns == 0 { t.url.clone() } else { t.pin_home().to_owned() }) };
    let _ = rig.m[d].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[e].words());
    turns(&rig, 14, &[2, 1, 0]);
    let look = |rig: &Rig| {
        let s = rig.m[b].store.snapshot();
        let members = crate::adapters::pinned::pinned_members(&s);
        let is_pin = |t: &ardia_state::tabs::Tab| t.pin.is_some() || members.contains(&t.id);
        let mut all: Vec<String> = s.tabs.values().filter(|t| t.profile_id == rig.p[b] && (t.id == tab || t.url == address || t.url == own || t.url == other)).map(|t| format!("{} {} shows {}{}", if t.id == tab { "old tab" } else { "new tab" }, if is_pin(t) { "is the pin," } else { "is ordinary," }, t.url.replace("https://", ""), if is_pin(t) { format!(" home {}", t.pin_home().replace("https://", "")) } else { String::new() })).collect();
        all.sort();
        (s.tabs.values().any(|t| t.profile_id == rig.p[b] && t.url == address), s.tabs.get(&tab).is_some_and(|t| is_pin(t)), all.len(), all.join(" + "))
    };
    let now = look(&rig);
    let want = ardia_state::actions::same_address(address, &returned) || (returns == 0 && ardia_state::actions::same_address(address, own));
    for c in 0..3 { rig.restart(c); }
    turns(&rig, 8, &[2, 1, 0]);
    let end = look(&rig);
    let spreads = !want && (0..3).filter(|c| *c != b).any(|c| { let s = rig.m[c].store.snapshot(); let members = crate::adapters::pinned::pinned_members(&s); s.tabs.values().any(|t| (t.pin.is_some() || members.contains(&t.id)) && (t.url == address || t.pin_home() == address)) });
    let back = (0..3).all(|c| { let s = rig.m[c].store.snapshot(); let members = crate::adapters::pinned::pinned_members(&s); s.tabs.values().any(|t| (t.pin.is_some() || members.contains(&t.id)) && [own, other].contains(&t.pin_home())) });
    let verdict = if !back { "pin not back" } else if !want && (!now.0 || !end.0) { "PAGE LOST" } else if spreads && address != other { "PAGE ON ANOTHER COMPUTER" } else if want && !now.1 { "known: there twice" } else if now.1 != want { "OTHER TAB THAN EXPECTED" } else if want && now.2 != 1 { "TWICE" } else { "right" };
    let name = |c: usize| ["A", "B", "C"][c];
    format!("{verdict} | B shows {} | returns {} | {} | {} | shared address {}, when it came back {}, so B's tab should be {} | NOW {} | AFTER A RESTART {} | {} removes, {} brings it back, tab on {} | {}", EITHER[shows], RETURNS[returns], if loaded { "B loaded" } else { "B not loaded" }, if a_loaded { "A loaded" } else { "A not loaded" }, record.replace("https://", ""), returned.replace("https://", ""), if want { "the pin" } else { "an ordinary tab" }, now.3, end.3, name(e), name(d), name(b), ["only A had it before", "A and B had it before"][had])
}

#[test]
fn either_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for had in 0..2 { for shows in 0..4 { for returns in 0..3 { for loaded in [false, true] { for a_loaded in [false, true] { for d in 0..3 { for e in 0..3 { if d != e { ways.push((had, shows, returns, loaded, a_loaded, d, e)); } } } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| std::panic::catch_unwind(|| either_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect();
    println!("CASE sum {} either rows", rows.len());
    for row in rows { println!("CASE either {row}"); }
}

const OPEN_STEP: [&str; 5] = ["nobody does anything", "A closes its leftover tab", "A moves on to another page in it", "B pins its leftover tab again while it shows another page", "B pins its leftover tab again, still on X"];

fn full(rig: &Rig, c: usize, action: Action) -> bool {
    let before = rig.m[c].store.snapshot();
    let did = rig.m[c].store.dispatch(action).is_ok();
    let after = rig.m[c].store.snapshot();
    rig.m[c].engine.note_pin_choices(&before, &after);
    rig.m[c].engine.record_open_tab_closes(&crate::adapters::pinned::open_tabs::closed_open_tabs(&before, &after, false));
    did
}

fn open_row(kind: usize, on: bool, step: usize, remover: usize, restart: bool, b_asleep: bool) -> String {
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(kind, false, 0);
    let turns = |rig: &Rig, n: usize| for _ in 0..n { for d in [2, 1, 0] { rig.m[d].cycles(1); } };
    let (x, elsewhere) = (SPOTS[3], "https://elsewhere.example/page");
    if on {
        let profile = rig.p[0].clone();
        full(&rig, 0, Action::UpdateProfile { profile: profile.clone(), patch: ProfilePatch { sync_tabs: Some(true), ..ProfilePatch::default() } });
        if !rig.m[0].engine.set_open_tabs_synced(&profile, true) { return "NOT REACHED switching on".into(); }
        turns(&rig, 8);
        if !(0..3).all(|c| { let s = rig.m[c].store.snapshot(); s.profiles[&rig.p[c]].sync_tabs }) { return "NOT REACHED on everywhere".into(); }
    }
    let (Some(on_a), Some(on_b)) = (rig.find(0, x), rig.find(1, x)) else { return "NOT REACHED pin".into() };
    let set = |rig: &Rig, c: usize, tab: &TabId, loaded: bool| { let _ = rig.m[c].store.edit(|s| { let mut next = s.clone(); if let Some(t) = std::sync::Arc::make_mut(&mut next.tabs).get_mut(tab) { std::sync::Arc::make_mut(t).page = if loaded { ardia_state::model::TabPage::LOADED } else { ardia_state::model::TabPage::ASLEEP }; } Some((next, ())) }); };
    set(&rig, 0, &on_a, true);
    set(&rig, 1, &on_b, true);
    let Some(there) = rig.find(remover, x) else { return "NOT REACHED remover".into() };
    full(&rig, remover, Action::SetPin { tab: there, pin: None });
    turns(&rig, 8);
    let tell = |rig: &Rig| (0..3).map(|c| {
        let s = rig.m[c].store.snapshot();
        let members = crate::adapters::pinned::pinned_members(&s);
        let mut all: Vec<String> = s.tabs.values().filter(|t| t.profile_id == rig.p[c] && [x, elsewhere].iter().any(|u| t.url == *u || t.pin_home() == *u)).map(|t| {
            let is_pin = t.pin.is_some() || members.contains(&t.id);
            let who = if t.id == on_a && t.id == on_b { "shared id" } else if t.id == on_a { "A's id" } else if t.id == on_b { "B's id" } else { "new id" };
            format!("{} {}{} ({who}{})", if t.url == x { "X" } else { "ELSEWHERE" }, if is_pin { "pin" } else { "tab" }, if is_pin && t.pin_home() != t.url { " away from home" } else { "" }, if t.pin_key.is_some() { ", other key" } else { "" })
        }).collect();
        all.sort();
        format!("{} [{}]", ["A", "B", "C"][c], all.join(" + "))
    }).collect::<Vec<_>>().join(" ");
    let start = tell(&rig);
    let url_of = |rig: &Rig, c: usize, tab: &TabId| rig.m[c].store.snapshot().tabs.get(tab).map(|t| t.url.clone());
    if url_of(&rig, 0, &on_a).as_deref() != Some(x) || url_of(&rig, 1, &on_b).as_deref() != Some(x) || (0..3).any(|c| pins_at(&rig, c, x) > 0) { return format!("NOT REACHED both leftover tabs | {start}"); }
    let go = |rig: &Rig, c: usize, tab: &TabId| full(rig, c, Action::UpdatePage { tab: tab.clone(), update: ardia_state::actions::PageUpdate { url: Some(elsewhere.into()), title: Some("Elsewhere".into()), ..Default::default() } });
    if b_asleep { set(&rig, 1, &on_b, false); }
    let did = match step {
        1 => full(&rig, 0, Action::CloseTabs { tabs: vec![on_a.clone()], last_closes_window: false }),
        2 => go(&rig, 0, &on_a),
        3 => go(&rig, 1, &on_b) && full(&rig, 1, Action::SetPin { tab: on_b.clone(), pin: Some(TabPin::Row) }),
        4 => full(&rig, 1, Action::SetPin { tab: on_b.clone(), pin: Some(TabPin::Row) }),
        _ => true,
    };
    turns(&rig, 10);
    let after = tell(&rig);
    if restart { for c in 0..3 { rig.restart(c); } }
    turns(&rig, 8);
    let end = tell(&rig);
    let b_url = url_of(&rig, 1, &on_b);
    let pins = |url: &str| (0..3).map(|c| pins_at(&rig, c, url)).collect::<Vec<_>>();
    let verdict = if !did { "NOT REACHED step" } else { match step {
        0..=2 => match b_url.as_deref() { None => "B'S TAB IS GONE", Some(u) if u == elsewhere => "B'S TAB MOVED ON TOO", Some(_) if pins(x) != [0, 0, 0] => "OLD PIN IS BACK", _ => "right" },
        3 => if pins(x) != [0, 0, 0] { "OLD PIN IS BACK" } else if pins(elsewhere) != [1, 1, 1] { "NEW PIN NOT ONCE EVERYWHERE" } else if url_of(&rig, 0, &on_a).as_deref() != Some(x) { "A'S LEFTOVER TAB CHANGED" } else { "right" },
        _ => if pins(x) == [1, 1, 1] { "right" } else { "PIN NOT ONCE EVERYWHERE" },
    } };
    format!("{verdict} | {} | {} | {} | {} removed the pin | {} | {} | START {start} | AFTER {after} | END {end}", ["only A had X before", "old keys", "old keys, C changed a page", "A and B had X before"][kind], if on { "All Open Tabs synced" } else { "open tabs not synced" }, OPEN_STEP[step], ["A", "B", "C"][remover], if restart { "then all restart" } else { "only syncing" }, if b_asleep { "B's tab asleep" } else { "B's tab loaded" })
}

#[test]
fn open_tabs_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for kind in 0..4 { for on in [true, false] { for step in 0..OPEN_STEP.len() { for remover in 0..3 { for restart in [false, true] { for b_asleep in [false, true] { ways.push((kind, on, step, remover, restart, b_asleep)); } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| std::panic::catch_unwind(|| open_row(w.0, w.1, w.2, w.3, w.4, w.5)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect();
    println!("CASE sum {} open rows", rows.len());
    for row in rows { println!("CASE open {row}"); }
}

const MANY: [&str; 4] = ["B is on another page in it", "B is on another page of the same site", "the tab still shows X", "A and B are on different pages"];

const SWITCH: [&str; 5] = ["open tabs not synced", "All Open Tabs synced", "turned on on B after it moved on", "turned on on the one that brings the pin back, while it is away", "synced, then turned off on B after it moved on"];

fn switch_open_tabs(rig: &Rig, c: usize, on: bool) -> bool {
    let profile = rig.p[c].clone();
    full(rig, c, Action::UpdateProfile { profile: profile.clone(), patch: ProfilePatch { sync_tabs: Some(on), ..ProfilePatch::default() } });
    rig.m[c].engine.set_open_tabs_synced(&profile, on);
    rig.m[c].store.snapshot().profiles[&profile].sync_tabs == on
}

fn many_row(kind: usize, mode: usize, page: usize, route: usize, top: bool, d: usize, e: usize, b_asleep: bool) -> String {
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(kind, false, 0);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    let b = 3 - d - e;
    let (x, elsewhere, third) = (SPOTS[3], ["https://elsewhere.example/page", "https://p3.example/inbox", SPOTS[3], "https://elsewhere.example/page"][page], "https://third.example/page");
    let on = mode == 1 || mode == 4;
    if on {
        let profile = rig.p[0].clone();
        full(&rig, 0, Action::UpdateProfile { profile: profile.clone(), patch: ProfilePatch { sync_tabs: Some(true), ..ProfilePatch::default() } });
        if !rig.m[0].engine.set_open_tabs_synced(&profile, true) { return "NOT REACHED switching on".into(); }
        turns(&rig, 8, &[2, 1, 0]);
        if !(0..3).all(|c| { let s = rig.m[c].store.snapshot(); s.profiles[&rig.p[c]].sync_tabs }) { return "NOT REACHED on everywhere".into(); }
    }
    let set = |rig: &Rig, c: usize, tab: &TabId, loaded: bool| { let _ = rig.m[c].store.edit(|s| { let mut next = s.clone(); if let Some(t) = std::sync::Arc::make_mut(&mut next.tabs).get_mut(tab) { std::sync::Arc::make_mut(t).page = if loaded { ardia_state::model::TabPage::LOADED } else { ardia_state::model::TabPage::ASLEEP }; } Some((next, ())) }); };
    let (Some(on_b), Some(on_e)) = (rig.find(b, x), rig.find(e, x)) else { return "NOT REACHED pin".into() };
    set(&rig, b, &on_b, true);
    set(&rig, e, &on_e, true);
    let others: Vec<usize> = (0..3).filter(|n| *n != d).collect();
    if route == 0 { rig.m[d].engine.stop(false); }
    full(&rig, e, Action::SetPin { tab: on_e.clone(), pin: None });
    turns(&rig, 6, &others);
    let go = |rig: &Rig, c: usize, tab: &TabId, url: &str| full(rig, c, Action::UpdatePage { tab: tab.clone(), update: ardia_state::actions::PageUpdate { url: Some(url.into()), title: Some("Another".into()), ..Default::default() } });
    if !rig.m[b].store.snapshot().tabs.contains_key(&on_b) { return "NOT REACHED tab was closed".into(); }
    let mut did = page == 2 || go(&rig, b, &on_b, elsewhere);
    if page == 3 { did &= go(&rig, e, &on_e, third); }
    turns(&rig, 6, &others);
    if mode == 2 || mode == 4 { did &= switch_open_tabs(&rig, b, mode == 2); turns(&rig, 6, &others); did &= rig.m[e].store.snapshot().profiles[&rig.p[e]].sync_tabs == (mode == 2); }
    if mode == 3 { did &= switch_open_tabs(&rig, d, true); }
    if b_asleep { set(&rig, b, &on_b, false); }
    let count = |rig: &Rig| -> Vec<String> { (0..3).map(|c| {
        let s = rig.m[c].store.snapshot();
        let members = crate::adapters::pinned::pinned_members(&s);
        let mut all: Vec<String> = s.tabs.values().filter(|t| t.profile_id == rig.p[c] && [x, elsewhere, third].iter().any(|u| t.url == *u || t.pin_home() == *u)).map(|t| format!("{} {}", if t.url == x { "X" } else if t.url == third { "THIRD" } else { "OTHER" }, if t.pin.is_some() || members.contains(&t.id) { "pin" } else { "tab" })).collect();
        all.sort();
        all.join("+")
    }).collect() };
    let start = count(&rig);
    let moved = rig.find(d, x).is_some_and(|t| if top { full(&rig, d, Action::SetPin { tab: t, pin: Some(TabPin::TILE) }) } else { group_named(&rig, d, &["Shelf"]).is_some_and(|group| full(&rig, d, Action::DropIntoGroup { group, tabs: vec![t] })) });
    if route == 0 { let _ = rig.m[d].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[e].words()); }
    turns(&rig, 14, &[2, 1, 0]);
    let after = count(&rig);
    turns(&rig, 10, &[2, 1, 0]);
    let more = count(&rig);
    for c in 0..3 { rig.restart(c); }
    turns(&rig, 8, &[2, 1, 0]);
    let end = count(&rig);
    let of = |what: &str, c: usize| end[c].split('+').filter(|t| *t == what).count();
    let totals: Vec<usize> = end.iter().map(|x| if x.is_empty() { 0 } else { x.split('+').count() }).collect();
    let most = (0..3).map(|c| of("OTHER tab", c).max(of("X tab", c)).max(of("THIRD tab", c))).max().unwrap_or(0);
    let pins: Vec<usize> = (0..3).map(|c| pins_at(&rig, c, x)).collect();
    let still = page == 2 || rig.m[b].store.snapshot().tabs.values().any(|t| t.url == elsewhere);
    let verdict = if !did || !moved { "NOT REACHED" } else if pins == [0, 0, 0] { "pin stays removed" } else if pins != [1, 1, 1] { "PIN NOT ONCE EVERYWHERE" } else if !still { "PAGE LOST" } else if most > 1 { "TABS MULTIPLY" } else { "right" };
    let name = |c: usize| ["A", "B", "C"][c];
    format!("{verdict} | {} | {} | {} | {} | {} | {} removes, {} brings it back, tab on {} | {} | START {} | AFTER {} | 10 MORE {} | RESTART {} | TABS {totals:?}", ["only A had X before", "old keys", "old keys, C changed a page", "A and B had X before"][kind], SWITCH[mode], MANY[page], ["sync off and on", "only offline"][route], if top { "Top App" } else { "into Shelf" }, name(e), name(d), name(b), if b_asleep { "asleep" } else { "awake" }, start.join(" / "), after.join(" / "), more.join(" / "), end.join(" / "))
}

#[test]
fn many_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for kind in 0..4 { for mode in 0..SWITCH.len() { for page in 0..4 { for route in 0..2 { for top in [false, true] { for d in 0..3 { for e in 0..3 { for b_asleep in [false, true] { if d != e { ways.push((kind, mode, page, route, top, d, e, b_asleep)); } } } } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| std::panic::catch_unwind(|| many_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect();
    println!("CASE sum {} many rows", rows.len());
    for row in rows { println!("CASE many {row}"); }
}

const SHARING: [&str; 4] = ["each window has its own tabs", "tabs shared", "sharing turned on after B moved on", "sharing turned off after B moved on"];
const ELSEWHERE: &str = "https://elsewhere.example/page";
const NEXT: &str = "https://next.example/page";

fn fresh_ids() -> ardia_state::ids::IdGen { ardia_state::ids::IdGen::with_launch(&format!("w-{}", uuid::Uuid::new_v4().simple())) }

fn make_live(store: &ardia_state::BrowserStore, tab: &TabId) -> TabId {
    let ids = fresh_ids();
    store.edit(|s| {
        let now = ardia_state::store::now_ms();
        if s.tabs.get(tab)?.page.has_page() { return Some((s.clone(), tab.clone())); }
        if let Some((next, live)) = ardia_state::pin_share::handed_off(s, tab) { return Some((next.settled_after(s, now, &ids), live)); }
        let mut next = s.clone();
        let t = std::sync::Arc::make_mut(&mut next.tabs).get_mut(tab)?;
        std::sync::Arc::make_mut(t).page = ardia_state::model::TabPage::LOADED;
        Some((next.settled_after(s, now, &ids), tab.clone()))
    }).unwrap_or_else(|| tab.clone())
}

fn ordinary(s: &ardia_state::BrowserState, window: &WindowId, url: &str) -> Vec<TabId> {
    let members = crate::adapters::pinned::pinned_members(s);
    let Some(w) = s.windows.get(window) else { return Vec::new() };
    w.tab_ids.iter().filter(|id| s.tabs.get(*id).is_some_and(|t| t.url == url && t.pin.is_none() && !members.contains(&t.id))).cloned().collect()
}

fn window_pins(s: &ardia_state::BrowserState, window: &WindowId, url: &str) -> usize {
    let members = crate::adapters::pinned::pinned_members(s);
    s.windows.get(window).map_or(0, |w| w.tab_ids.iter().filter(|id| s.tabs.get(*id).is_some_and(|t| t.pin_home() == url && (t.pin.is_some() || members.contains(&t.id)))).count())
}

fn page_to(url: &str) -> ardia_state::actions::PageUpdate { ardia_state::actions::PageUpdate { url: Some(url.into()), title: Some("Another".into()), ..Default::default() } }

fn linked(state: &ardia_state::BrowserState, wins: &[WindowId]) -> (bool, String) {
    let had: Vec<bool> = wins.iter().map(|w| !ordinary(state, w, ELSEWHERE).is_empty()).collect();
    let (mut all, mut out) = (true, Vec::new());
    for (n, w) in wins.iter().enumerate() {
        let Some(tab) = ordinary(state, w, ELSEWHERE).first().cloned() else { continue };
        let store = ardia_state::BrowserStore::in_memory(state.clone(), fresh_ids());
        let live = make_live(&store, &tab);
        let went = store.dispatch(Action::UpdatePage { tab: live, update: page_to(NEXT) }).is_ok();
        let s = store.snapshot();
        let follow: Vec<String> = wins.iter().map(|w| format!("{}+{}", ordinary(&s, w, NEXT).len(), ordinary(&s, w, ELSEWHERE).len())).collect();
        let store = ardia_state::BrowserStore::in_memory(state.clone(), fresh_ids());
        let closed = store.dispatch(Action::CloseTabs { tabs: vec![tab], last_closes_window: false }).is_ok();
        let s = store.snapshot();
        let left: Vec<String> = wins.iter().map(|w| ordinary(&s, w, ELSEWHERE).len().to_string()).collect();
        all &= went && closed && follow.iter().zip(&had).all(|(f, had)| !had || f == "1+0") && left.iter().all(|n| n == "0");
        out.push(format!("from {}: next {} left after closing {}", n + 1, follow.join(","), left.join(",")));
    }
    (all, out.join("; "))
}

fn windows_row(kind: usize, mode: usize, many: usize, asleep: bool, live: usize, route: usize, place: usize, d: usize, e: usize) -> String {
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(kind, false, 0);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    let b = 3 - d - e;
    let x = SPOTS[3];
    let share = |rig: &Rig, on: bool| full(rig, b, Action::UpdateSettings { patch: ardia_state::settings::SettingsPatch::new().set("shareTabsAcrossWindows", on), from_sync: false }) && rig.m[b].store.snapshot().settings.share_tabs_across_windows == on;
    if (mode == 1 || mode == 3) && !share(&rig, true) { return "NOT REACHED switching on".into(); }
    while rig.windows(b).len() < many { open_win(&rig.m[b].store, &rig.p[b], Some(&format!("https://front{}.example/", rig.windows(b).len()))); }
    turns(&rig, 6, &[2, 1, 0]);
    let wins = rig.windows(b);
    let front = |rig: &Rig| full(rig, b, Action::FocusWindow { window: wins[0].clone() });
    front(&rig);
    if wins.iter().any(|w| window_pins(&rig.m[b].store.snapshot(), w, x) != 1) { return "NOT REACHED the pin in every window".into(); }
    let others: Vec<usize> = (0..3).filter(|n| *n != d).collect();
    if route == 0 { rig.m[d].engine.stop(false); }
    let Some(on_e) = rig.find(e, x) else { return "NOT REACHED pin".into() };
    if ordinary(&rig.m[b].store.snapshot(), &wins[0], x).is_empty() {
        for w in &wins {
            let s = rig.m[b].store.snapshot();
            let Some(own) = s.windows[w].tab_ids.iter().find(|id| s.tabs[*id].pin_home() == x).cloned() else { continue };
            if w == &wins[live] { make_live(&rig.m[b].store, &own); }
        }
    }
    full(&rig, e, Action::SetPin { tab: on_e, pin: None });
    turns(&rig, 6, &others);
    let s = rig.m[b].store.snapshot();
    let left: Vec<usize> = wins.iter().map(|w| ordinary(&s, w, x).len()).collect();
    let mine = ordinary(&s, &wins[live], x).first().cloned().or_else(|| wins.iter().find_map(|w| ordinary(&s, w, x).first().cloned()));
    let Some(mine) = mine else { return "NOT REACHED no leftover tab".into() };
    let mine = make_live(&rig.m[b].store, &mine);
    let mut did = full(&rig, b, Action::UpdatePage { tab: mine, update: page_to(ELSEWHERE) });
    turns(&rig, 4, &others);
    if mode >= 2 { did &= share(&rig, mode == 2); turns(&rig, 4, &others); }
    if asleep {
        for w in &wins {
            let s = rig.m[b].store.snapshot();
            let other = s.windows[w].tab_ids.iter().find(|id| s.tabs.get(*id).is_some_and(|t| t.url.contains("front") || t.url.contains("filler"))).cloned();
            if let Some(tab) = other { full(&rig, b, Action::ActivateTab { tab }); }
        }
        let s = rig.m[b].store.snapshot();
        let tabs: Vec<TabId> = wins.iter().flat_map(|w| ordinary(&s, w, ELSEWHERE)).collect();
        did &= full(&rig, b, Action::SleepTabs { tabs: tabs.clone() });
        did &= tabs.iter().all(|t| rig.m[b].store.snapshot().tabs.get(t).is_some_and(|t| !t.page.has_page()));
    }
    front(&rig);
    let look = |rig: &Rig| -> (Vec<[usize; 3]>, String) {
        let s = rig.m[b].store.snapshot();
        let n: Vec<[usize; 3]> = wins.iter().map(|w| [ordinary(&s, w, ELSEWHERE).len(), window_pins(&s, w, x), ordinary(&s, w, x).len()]).collect();
        let text: Vec<String> = wins.iter().zip(&n).map(|(w, n)| {
            let kinds: Vec<&str> = ordinary(&s, w, ELSEWHERE).iter().map(|id| match s.tabs[id].page.kind { ardia_state::model::PageKind::Idle => "idle", ardia_state::model::PageKind::Asleep => "asleep", ardia_state::model::PageKind::Frozen { .. } => "shown elsewhere", _ => "live" }).collect();
            format!("page {} pin {} X {} ({})", n[0], n[1], n[2], kinds.join("+"))
        }).collect();
        (n, text.join(" / "))
    };
    let (before, start) = look(&rig);
    let (was, before_link) = linked(&rig.m[b].store.snapshot(), &wins);
    let moved = rig.find(d, x).is_some_and(|t| match place { 0 => into(&rig, d, 3, &["Shelf"]) && loosened(&rig, d, 3), 1 => into(&rig, d, 3, &["Shelf"]), _ => full(&rig, d, Action::SetPin { tab: t, pin: Some(TabPin::TILE) }) });
    if let Some(tab) = rig.find(d, x) { want_from(&rig, d, &tab); }
    if route == 0 { let _ = rig.m[d].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[e].words()); }
    turns(&rig, 14, &[2, 1, 0]);
    let shares = rig.m[b].store.snapshot().settings.share_tabs_across_windows;
    let judge = |rig: &Rig| -> (Vec<&'static str>, String, String) {
        let (now, text) = look(rig);
        let (still, link) = linked(&rig.m[b].store.snapshot(), &wins);
        let away = [d, e].iter().any(|c| rig.m[*c].store.snapshot().tabs.values().any(|t| t.url == ELSEWHERE));
        let mut bad = Vec::new();
        if now.iter().all(|n| n[0] == 0) { bad.push("PAGE GONE"); } else {
            if now.iter().any(|n| n[0] > 1) { bad.push("PAGE TWICE IN A WINDOW"); }
            if now.iter().zip(&before).any(|(n, was)| n[0] < was[0]) { bad.push("PAGE MISSING IN A WINDOW"); }
            if shares && !still { bad.push("NOT LINKED"); }
        }
        if now.iter().any(|n| n[1] != 1) { bad.push("PIN NOT ONCE PER WINDOW"); }
        if away { bad.push("PAGE ON ANOTHER COMPUTER"); }
        (bad, text, link)
    };
    let (bad, after, after_link) = judge(&rig);
    turns(&rig, 10, &[2, 1, 0]);
    let more = look(&rig).1;
    for c in 0..3 { rig.restart(c); }
    turns(&rig, 8, &[2, 1, 0]);
    let same = wins.iter().all(|w| rig.m[b].store.snapshot().windows.contains_key(w));
    let (bad_end, end, end_link) = judge(&rig);
    let pins: Vec<usize> = (0..3).map(|c| pins_at(&rig, c, x)).collect();
    let verdict = if !did || !moved || before.iter().all(|n| n[0] == 0) || !same { "NOT REACHED".to_owned() } else if pins == [0, 0, 0] { "pin stays removed".to_owned() } else if bad.is_empty() && bad_end.is_empty() { "right".to_owned() } else if bad == bad_end { bad.join(" + ") } else { format!("{} THEN AFTER A RESTART {}", if bad.is_empty() { "right".into() } else { bad.join(" + ") }, if bad_end.is_empty() { "right".into() } else { bad_end.join(" + ") }) };
    let name = |c: usize| ["A", "B", "C"][c];
    format!("{verdict} | {} | {} | {many} windows | {} | {} | {} | {} | {} removes, {} brings it back, windows on {} | X LEFT {left:?} did {did} moved {moved} | START {start} | LINKED BEFORE {was} {before_link} | AFTER {after} | LINK {after_link} | 10 MORE {more} | RESTART {end} | LINK {end_link} | SHARES {shares}/{} | PINS {pins:?} | SHAPE {}", ["only A had X before", "old keys", "old keys, C changed a page", "A and B had X before"][kind], SHARING[mode], if asleep { "asleep" } else { "awake" }, if live == 0 { "used in the front window" } else { "used in the other window" }, ["sync off and on", "only offline"][route], ["loose row", "into Shelf", "Top App"][place], name(e), name(d), name(b), rig.m[b].store.snapshot().settings.share_tabs_across_windows, shape_word(&rig))
}

#[test]
fn windows_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for kind in 0..4 { for mode in 0..4 { for many in [2, 3] { for asleep in [false, true] { for live in 0..2 { for route in 0..2 { for place in 0..3 { for d in 0..3 { for e in 0..3 { if d != e { ways.push((kind, mode, many, asleep, live, route, place, d, e)); } } } } } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| std::panic::catch_unwind(|| windows_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7, w.8)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect();
    println!("CASE sum {} windows rows", rows.len());
    for row in rows { println!("CASE windows {row}"); }
}

thread_local! {
    static AS_MAIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static HITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn as_main() -> bool { AS_MAIN.with(|m| m.get()) }

pub(crate) fn note_rule() { HITS.with(|h| h.set(h.get() + 1)); }

const Y_PAGE: &str = "https://elsewhere.example/page";
const Z_PAGE: &str = "https://third.example/page";
const W_PAGE: &str = "https://fourth.example/page";
const N_PAGE: &str = "https://never.example/page";
const S_PAGE: &str = "https://elsewhere.example/page/";
const P_PAGE: &str = "https://elsewhere.example/page#part";
const Q_PAGE: &str = "https://elsewhere.example/page?x=1";

struct Shared { rig: Rig, old: [bool; 3], hits: std::cell::RefCell<[usize; 3]>, _first: tempfile::TempDir }

fn letter(url: &str) -> Option<&'static str> { if url == SPOTS[3] { Some("X") } else if url == Y_PAGE { Some("Y") } else if url == Z_PAGE { Some("Z") } else if url == W_PAGE { Some("W") } else if url == N_PAGE { Some("N") } else if url == S_PAGE { Some("S") } else if url == P_PAGE { Some("P") } else if url == Q_PAGE { Some("Q") } else { None } }

impl Shared {
    fn new(kind: usize, old: [bool; 3]) -> Result<Shared, String> {
        let me = Shared::plain(kind, old);
        if !me.switch_on() { return Err("NOT REACHED switching on".into()); }
        me.turns(8, &[2, 1, 0]);
        if !me.on_everywhere() { return Err("NOT REACHED on everywhere".into()); }
        *me.hits.borrow_mut() = [0; 3];
        Ok(me)
    }
    fn switch_on(&self) -> bool {
        let profile = self.rig.p[0].clone();
        full(&self.rig, 0, Action::UpdateProfile { profile: profile.clone(), patch: ProfilePatch { sync_tabs: Some(true), ..ProfilePatch::default() } });
        self.rig.m[0].engine.set_open_tabs_synced(&profile, true)
    }
    fn on_everywhere(&self) -> bool { (0..3).all(|c| self.rig.m[c].store.snapshot().profiles[&self.rig.p[c]].sync_tabs) }
    fn plain(kind: usize, old: [bool; 3]) -> Shared {
        ardia_state::store::set_ticks(0);
        let real = ardia_state::store::now_ms();
        ardia_state::store::set_ticks(real);
        let (rig, first) = shelf_start(kind, false, 0);
        Shared { rig, old, hits: Default::default(), _first: first }
    }
    fn cyc(&self, c: usize, n: usize) {
        for _ in 0..n {
            AS_MAIN.with(|m| m.set(self.old[c]));
            let was = HITS.with(|h| h.get());
            self.rig.m[c].cycles(1);
            self.hits.borrow_mut()[c] += HITS.with(|h| h.get()) - was;
            AS_MAIN.with(|m| m.set(false));
        }
    }
    fn turns(&self, n: usize, there: &[usize]) { for _ in 0..n { for c in there { self.cyc(*c, 1); } } }
    fn page(&self, c: usize, tab: &TabId, loaded: bool) {
        let _ = self.rig.m[c].store.edit(|s| { let mut next = s.clone(); if let Some(t) = std::sync::Arc::make_mut(&mut next.tabs).get_mut(tab) { std::sync::Arc::make_mut(t).page = if loaded { ardia_state::model::TabPage::LOADED } else { ardia_state::model::TabPage::ASLEEP }; } Some((next, ())) });
    }
    fn go(&self, c: usize, tab: &TabId, url: &str, asleep: bool) -> bool {
        self.page(c, tab, true);
        let did = full(&self.rig, c, Action::UpdatePage { tab: tab.clone(), update: ardia_state::actions::PageUpdate { url: Some(url.into()), title: Some("Another".into()), ..Default::default() } });
        if asleep { self.page(c, tab, false); }
        did
    }
    fn removed_by(&self, e: usize, there: &[usize]) -> Result<Vec<Option<TabId>>, String> {
        let on: Vec<Option<TabId>> = (0..3).map(|c| self.rig.find(c, SPOTS[3])).collect();
        if on.iter().any(|t| t.is_none()) { return Err("NOT REACHED pin".into()); }
        for c in there { if let Some(tab) = &on[*c] { self.page(*c, tab, true); } }
        full(&self.rig, e, Action::SetPin { tab: on[e].clone().unwrap(), pin: None });
        self.turns(6, there);
        if there.iter().any(|c| pins_at(&self.rig, *c, SPOTS[3]) != 0 || !self.rig.m[*c].store.snapshot().tabs.contains_key(on[*c].as_ref().unwrap())) { return Err("NOT REACHED leftover tabs".into()); }
        Ok(on)
    }
    fn bring_back(&self, d: usize, e: usize, off: bool) -> bool {
        let moved = into(&self.rig, d, 3, &["Shelf"]);
        if off { let _ = self.rig.m[d].engine.enter_phrase(&pstr(self.rig.folder.path()), &self.rig.m[e].words()); }
        self.cyc(d, 2);
        moved
    }
    fn entries(&self) -> Vec<Vec<(String, String)>> {
        (0..3).map(|c| {
            let s = self.rig.m[c].store.snapshot();
            let members = crate::adapters::pinned::pinned_members(&s);
            let mut all: Vec<(String, String)> = s.tabs.values().filter(|t| t.profile_id == self.rig.p[c]).filter_map(|t| {
                let pin = t.pin.is_some() || members.contains(&t.id);
                let (shows, home) = (letter(&t.url), letter(t.pin_home()));
                let text = if pin { let home = home.or(shows)?; if shows == Some(home) { format!("{home} pin") } else { format!("{home} pin showing {}", shows.unwrap_or("?")) } } else { format!("{} tab", shows?) };
                Some((text, t.pin_key().to_owned()))
            }).collect();
            all.sort();
            all
        }).collect()
    }
    fn tell(&self) -> String { self.entries().iter().map(|c| if c.is_empty() { "-".to_owned() } else { c.iter().map(|e| e.0.clone()).collect::<Vec<_>>().join("+") }).collect::<Vec<_>>().join(" / ") }
    fn finish(mut self, did: bool, start: String, want: &[&str], label: String) -> String {
        let now = self.tell();
        self.turns(3, &[2, 1, 0]);
        let soon = self.tell();
        self.turns(10, &[2, 1, 0]);
        let later = self.tell();
        let files = |me: &Shared| -> std::collections::BTreeSet<_> { super::tests::folder_files(me.rig.folder.path()).into_iter().collect() };
        let known = files(&self);
        self.turns(4, &[2, 1, 0]);
        let calm = files(&self) == known && self.tell() == later;
        for c in 0..3 { self.rig.restart(c); }
        self.turns(8, &[2, 1, 0]);
        let (end, all) = (self.tell(), self.entries());
        let has = |c: usize, page: &str| all[c].iter().any(|(e, _)| e.starts_with(&format!("{page} ")) || e.ends_with(&format!("showing {page}")));
        let mut bad = Vec::new();
        for w in want {
            let page = &w[..1];
            let there = (0..3).filter(|c| has(*c, page)).count();
            if there == 0 { bad.push(format!("PAGE {page} GONE")); } else if there < 3 { bad.push(format!("PAGE {page} MISSING ON SOME")); }
        }
        let count = |c: usize, text: &str| all[c].iter().filter(|(e, _)| e == text).count();
        if (0..3).any(|c| all[c].iter().any(|(e, _)| count(c, e) > want.iter().filter(|w| *w == e).count().max(1))) { bad.push("DOUBLED".into()); }
        if (0..3).any(|c| want.iter().any(|w| { let n = want.iter().filter(|v| *v == w).count(); n > 1 && count(c, w) > 0 && count(c, w) < n })) { bad.push("ONE OF TWO GONE".into()); }
        if (0..3).any(|c| ["X", "Y", "Z", "W", "N", "S", "P", "Q"].iter().any(|p| count(c, &format!("{p} tab")) > 0 && !want.contains(&format!("{p} tab").as_str()))) { bad.push("EXTRA TAB".into()); }
        if (0..3).any(|c| want.iter().filter(|w| w.ends_with("pin")).any(|w| all[c].iter().filter(|(e, _)| e.starts_with(*w)).count() != 1)) { bad.push("PIN NOT ONCE EVERYWHERE".into()); }
        if (0..3).any(|c| all[c].iter().any(|(e, _)| e.contains("showing"))) { bad.push("PIN SHOWS ANOTHER PAGE".into()); }
        let texts: Vec<Vec<&String>> = all.iter().map(|c| c.iter().map(|e| &e.0).collect()).collect();
        if texts.windows(2).any(|x| x[0] != x[1]) { bad.push("COMPUTERS DIFFER".into()); } else if all.windows(2).any(|x| x[0] != x[1]) { bad.push("KEYS DIFFER".into()); }
        if !calm { bad.push("NOT AT REST".into()); }
        let verdict = if !did { "NOT REACHED step".to_owned() } else if bad.is_empty() { "right".to_owned() } else { bad.join(" + ") };
        let sum = |t: &str| t.split(" / ").map(|c| if c == "-" { 0 } else { c.split('+').count() }).collect::<Vec<_>>();
        format!("{verdict} | {label} | START {start} | NOW {now} | AFTER 3 {soon} | AFTER 13 {later} | END {end} | TABS {:?} {:?} {:?} {:?} | RULE {:?}", sum(&now), sum(&soon), sum(&later), sum(&end), self.hits.borrow())
    }
}

fn who(d: usize, e: usize, b: usize) -> String { let n = ["A", "B", "C"]; format!("{} removes, {} brings it back, {} goes on", n[e], n[d], n[b]) }

const HAD: [&str; 4] = ["only A had X before", "old keys", "old keys, C changed a page", "A and B had X before"];

fn stamp_row(kind: usize, d: usize, e: usize, off: bool, other: usize, change: usize, b_asleep: bool, e_asleep: bool) -> String {
    let b = 3 - d - e;
    let label = format!("{} | {} | {} | {} | {} | {} | {}", HAD[kind], who(d, e, b), if off { "sync off and on" } else { "only offline" }, ["the other shows the same page", "the other shows a different page", "the other already sent its key"][other], ["pin not changed again", "pin renamed in between", "pin moved in between"][change], if b_asleep { "goer asleep" } else { "goer awake" }, if e_asleep { "other asleep" } else { "other awake" });
    let me = match Shared::new(kind, [false; 3]) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let there = [b, e];
    if off { me.rig.m[d].engine.stop(false); }
    let on = match me.removed_by(e, &there) { Ok(on) => on, Err(e) => return format!("{e} | {label}") };
    let (on_b, on_e) = (on[b].clone().unwrap(), on[e].clone().unwrap());
    if e_asleep { me.page(e, &on_e, false); }
    let mut did = me.go(b, &on_b, Y_PAGE, b_asleep);
    if other == 1 { me.cyc(b, 2); did &= me.go(e, &on_e, Z_PAGE, e_asleep); } else {
        me.turns(4, &there);
        if me.rig.m[e].store.snapshot().tabs.get(&on_e).is_some_and(|t| t.url != Y_PAGE) { did &= me.go(e, &on_e, Y_PAGE, e_asleep); }
    }
    let start = me.tell();
    did &= me.bring_back(d, e, off);
    let (first, last) = if other == 2 { (e, b) } else { (b, e) };
    me.cyc(first, 2);
    did &= match change { 0 => true, 1 => me.rig.find(d, SPOTS[3]).is_some_and(|tab| full(&me.rig, d, Action::RenameTab { tab, title: Some("Named".into()) })), _ => into(&me.rig, d, 3, &["Case", "Team"]) };
    me.cyc(d, 1);
    me.cyc(last, 1);
    let want: &[&str] = if other == 1 { &["X pin", "Y tab", "Z tab"] } else { &["X pin", "Y tab"] };
    me.finish(did, start, want, label)
}

fn late_row(kind: usize, d: usize, e: usize, off: bool, order: usize, b_asleep: bool, e_asleep: bool) -> String {
    let b = 3 - d - e;
    let label = format!("{} | {} | {} | {} | {} | {}", HAD[kind], who(d, e, b), if off { "sync off and on" } else { "only offline" }, ["the pin reaches the other before the page", "page and pin reach the other together", "the other is off until the end", "the page reaches the other first"][order], if b_asleep { "goer asleep" } else { "goer awake" }, if e_asleep { "other asleep" } else { "other awake" });
    let me = match Shared::new(kind, [false; 3]) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let there = [b, e];
    if off { me.rig.m[d].engine.stop(false); }
    let on = match me.removed_by(e, &there) { Ok(on) => on, Err(e) => return format!("{e} | {label}") };
    let (on_b, on_e) = (on[b].clone().unwrap(), on[e].clone().unwrap());
    if e_asleep { me.page(e, &on_e, false); }
    let mut did = me.go(b, &on_b, Y_PAGE, b_asleep);
    match order { 0 => {} 3 => me.turns(4, &there), _ => me.cyc(b, 2) }
    let start = me.tell();
    did &= me.bring_back(d, e, off);
    match order {
        0 => { me.cyc(e, 2); me.cyc(b, 1); me.cyc(e, 1); }
        1 => { me.cyc(e, 2); me.cyc(b, 1); }
        2 => { me.turns(6, &[b, d]); me.cyc(e, 1); }
        _ => { me.cyc(e, 2); me.cyc(b, 1); }
    }
    me.finish(did, start, &["X pin", "Y tab"], label)
}

const OLD: [&str; 7] = ["the one that goes on is on main", "the one that removes is on main", "the one that brings it back is on main", "only the one that goes on is new", "only the one that removes is new", "only the one that brings it back is new", "all on main"];

fn mixed_row(kind: usize, d: usize, e: usize, off: bool, which: usize, differ: bool, asleep: bool) -> String {
    let b = 3 - d - e;
    let label = format!("{} | {} | {} | {} | {} | {}", HAD[kind], who(d, e, b), if off { "sync off and on" } else { "only offline" }, OLD[which], if differ { "on different pages" } else { "on the same page" }, if asleep { "asleep" } else { "awake" });
    let mut old = [false; 3];
    match which { 0 => old[b] = true, 1 => old[e] = true, 2 => old[d] = true, 3 => { old[e] = true; old[d] = true; } 4 => { old[b] = true; old[d] = true; } 5 => { old[b] = true; old[e] = true; } _ => old = [true; 3] }
    let me = match Shared::new(kind, old) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let there = [b, e];
    if off { me.rig.m[d].engine.stop(false); }
    let on = match me.removed_by(e, &there) { Ok(on) => on, Err(e) => return format!("{e} | {label}") };
    let (on_b, on_e) = (on[b].clone().unwrap(), on[e].clone().unwrap());
    if asleep { me.page(e, &on_e, false); }
    let mut did = me.go(b, &on_b, Y_PAGE, asleep);
    if differ { me.cyc(b, 2); did &= me.go(e, &on_e, Z_PAGE, asleep); } else { me.turns(4, &there); }
    let start = me.tell();
    did &= me.bring_back(d, e, off);
    me.turns(1, &there);
    let want: &[&str] = if differ { &["X pin", "Y tab", "Z tab"] } else { &["X pin", "Y tab"] };
    me.finish(did, start, want, label)
}

fn pinned_again_row(kind: usize, d: usize, e: usize, page: usize, between: bool, d_asleep: bool, e_asleep: bool, b_asleep: bool, folder: bool) -> String {
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} removes, {} pins it again, {} watches | {} | {} | {} | {} | {} | {}", HAD[kind], n[e], n[b], n[d], ["on the same page X", "after going on to Y", "after going on to Y, the remover is on Z"][page], if between { "sync in between" } else { "no sync in between" }, if d_asleep { "watcher asleep" } else { "watcher awake" }, if e_asleep { "remover asleep" } else { "remover awake" }, if b_asleep { "pinner asleep" } else { "pinner awake" }, if folder { "into Shelf" } else { "as a row" });
    let me = match Shared::new(kind, [false; 3]) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let on = match me.removed_by(e, &[b, e, d]) { Ok(on) => on, Err(e) => return format!("{e} | {label}") };
    let (on_b, on_d, on_e) = (on[b].clone().unwrap(), on[d].clone().unwrap(), on[e].clone().unwrap());
    if d_asleep { me.page(d, &on_d, false); }
    if e_asleep { me.page(e, &on_e, false); }
    let mut did = true;
    if page == 0 { if b_asleep { me.page(b, &on_b, false); } } else { did &= me.go(b, &on_b, Y_PAGE, b_asleep); }
    if page == 2 { did &= me.go(e, &on_e, Z_PAGE, e_asleep); }
    if between { me.turns(6, &[b, e, d]); }
    let start = me.tell();
    did &= if folder { group_named(&me.rig, b, &["Shelf"]).is_some_and(|group| full(&me.rig, b, Action::SetPin { tab: on_b.clone(), pin: Some(TabPin::Row) }) && full(&me.rig, b, Action::DropIntoGroup { group, tabs: vec![on_b.clone()] })) } else { full(&me.rig, b, Action::SetPin { tab: on_b.clone(), pin: Some(TabPin::Row) }) };
    me.cyc(b, 2);
    me.cyc(e, 1);
    me.cyc(d, 1);
    let want: &[&str] = match page { 0 => &["X pin"], 1 => &["Y pin"], _ => &["Y pin", "Z tab"] };
    me.finish(did, start, want, label)
}

fn roles() -> Vec<(usize, usize)> { (0..3).flat_map(|d| (0..3).filter(move |e| *e != d).map(move |e| (d, e))).collect() }

fn show_rows(name: &str, rows: Vec<String>) { println!("CASE sum {} {name} rows", rows.len()); for row in rows { println!("CASE {name} {row}"); } }

#[test]
fn stamp_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..4 { for (d, e) in roles() { for off in [false, true] { for o in 0..3 { for c in 0..3 { for x in [false, true] { for y in [false, true] { ways.push((k, d, e, off, o, c, x, y)); } } } } } } }
    show_rows("stamp", ways.par_iter().map(|w| std::panic::catch_unwind(|| stamp_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn late_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..4 { for (d, e) in roles() { for off in [false, true] { for o in 0..4 { for x in [false, true] { for y in [false, true] { ways.push((k, d, e, off, o, x, y)); } } } } } }
    show_rows("late", ways.par_iter().map(|w| std::panic::catch_unwind(|| late_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn mixed_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..4 { for (d, e) in roles() { for off in [false, true] { for o in 0..7 { for x in [false, true] { for y in [false, true] { ways.push((k, d, e, off, o, x, y)); } } } } } }
    show_rows("mixed", ways.par_iter().map(|w| std::panic::catch_unwind(|| mixed_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn pinned_again_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..4 { for (d, e) in roles() { for p in 0..3 { for between in [false, true] { for x in [false, true] { for y in [false, true] { for z in [false, true] { for f in [false, true] { ways.push((k, d, e, p, between, x, y, z, f)); } } } } } } } }
    show_rows("again", ways.par_iter().map(|w| std::panic::catch_unwind(|| pinned_again_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7, w.8)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

fn swindows_row(kind: usize, mode: usize, many: usize, asleep: bool, live: usize, route: usize, place: usize, d: usize, e: usize) -> String {
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(kind, false, 0);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for _ in 0..n { for d in there { rig.m[*d].cycles(1); } };
    let b = 3 - d - e;
    {
        let profile = rig.p[0].clone();
        full(&rig, 0, Action::UpdateProfile { profile: profile.clone(), patch: ProfilePatch { sync_tabs: Some(true), ..ProfilePatch::default() } });
        if !rig.m[0].engine.set_open_tabs_synced(&profile, true) { return "NOT REACHED switching on".into(); }
        turns(&rig, 8, &[2, 1, 0]);
        if !(0..3).all(|c| rig.m[c].store.snapshot().profiles[&rig.p[c]].sync_tabs) { return "NOT REACHED on everywhere".into(); }
    }
    let on_others = |rig: &Rig| -> Vec<usize> { [d, e].iter().map(|c| { let s = rig.m[*c].store.snapshot(); s.windows.keys().map(|w| ordinary(&s, w, ELSEWHERE).len()).sum() }).collect() };
    let x = SPOTS[3];
    let share = |rig: &Rig, on: bool| full(rig, b, Action::UpdateSettings { patch: ardia_state::settings::SettingsPatch::new().set("shareTabsAcrossWindows", on), from_sync: false }) && rig.m[b].store.snapshot().settings.share_tabs_across_windows == on;
    if (mode == 1 || mode == 3) && !share(&rig, true) { return "NOT REACHED switching on".into(); }
    while rig.windows(b).len() < many { open_win(&rig.m[b].store, &rig.p[b], Some(&format!("https://front{}.example/", rig.windows(b).len()))); }
    turns(&rig, 6, &[2, 1, 0]);
    let wins = rig.windows(b);
    let front = |rig: &Rig| full(rig, b, Action::FocusWindow { window: wins[0].clone() });
    front(&rig);
    if wins.iter().any(|w| window_pins(&rig.m[b].store.snapshot(), w, x) != 1) { return "NOT REACHED the pin in every window".into(); }
    let others: Vec<usize> = (0..3).filter(|n| *n != d).collect();
    if route == 0 { rig.m[d].engine.stop(false); }
    let Some(on_e) = rig.find(e, x) else { return "NOT REACHED pin".into() };
    if ordinary(&rig.m[b].store.snapshot(), &wins[0], x).is_empty() {
        for w in &wins {
            let s = rig.m[b].store.snapshot();
            let Some(own) = s.windows[w].tab_ids.iter().find(|id| s.tabs[*id].pin_home() == x).cloned() else { continue };
            if w == &wins[live] { make_live(&rig.m[b].store, &own); }
        }
    }
    full(&rig, e, Action::SetPin { tab: on_e, pin: None });
    turns(&rig, 6, &others);
    let s = rig.m[b].store.snapshot();
    let left: Vec<usize> = wins.iter().map(|w| ordinary(&s, w, x).len()).collect();
    let mine = ordinary(&s, &wins[live], x).first().cloned().or_else(|| wins.iter().find_map(|w| ordinary(&s, w, x).first().cloned()));
    let Some(mine) = mine else { return "NOT REACHED no leftover tab".into() };
    let mine = make_live(&rig.m[b].store, &mine);
    let mut did = full(&rig, b, Action::UpdatePage { tab: mine, update: page_to(ELSEWHERE) });
    turns(&rig, 4, &others);
    if mode >= 2 { did &= share(&rig, mode == 2); turns(&rig, 4, &others); }
    if asleep {
        for w in &wins {
            let s = rig.m[b].store.snapshot();
            let other = s.windows[w].tab_ids.iter().find(|id| s.tabs.get(*id).is_some_and(|t| t.url.contains("front") || t.url.contains("filler"))).cloned();
            if let Some(tab) = other { full(&rig, b, Action::ActivateTab { tab }); }
        }
        let s = rig.m[b].store.snapshot();
        let tabs: Vec<TabId> = wins.iter().flat_map(|w| ordinary(&s, w, ELSEWHERE)).collect();
        did &= full(&rig, b, Action::SleepTabs { tabs: tabs.clone() });
        did &= tabs.iter().all(|t| rig.m[b].store.snapshot().tabs.get(t).is_some_and(|t| !t.page.has_page()));
    }
    front(&rig);
    let look = |rig: &Rig| -> (Vec<[usize; 3]>, String) {
        let s = rig.m[b].store.snapshot();
        let n: Vec<[usize; 3]> = wins.iter().map(|w| [ordinary(&s, w, ELSEWHERE).len(), window_pins(&s, w, x), ordinary(&s, w, x).len()]).collect();
        let text: Vec<String> = wins.iter().zip(&n).map(|(w, n)| {
            let kinds: Vec<&str> = ordinary(&s, w, ELSEWHERE).iter().map(|id| match s.tabs[id].page.kind { ardia_state::model::PageKind::Idle => "idle", ardia_state::model::PageKind::Asleep => "asleep", ardia_state::model::PageKind::Frozen { .. } => "shown elsewhere", _ => "live" }).collect();
            format!("page {} pin {} X {} ({})", n[0], n[1], n[2], kinds.join("+"))
        }).collect();
        (n, text.join(" / "))
    };
    let (before, start) = look(&rig);
    let (was, before_link) = linked(&rig.m[b].store.snapshot(), &wins);
    let moved = rig.find(d, x).is_some_and(|t| match place { 0 => into(&rig, d, 3, &["Shelf"]) && loosened(&rig, d, 3), 1 => into(&rig, d, 3, &["Shelf"]), _ => full(&rig, d, Action::SetPin { tab: t, pin: Some(TabPin::TILE) }) });
    if route == 0 { let _ = rig.m[d].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[e].words()); }
    turns(&rig, 14, &[2, 1, 0]);
    let shares = rig.m[b].store.snapshot().settings.share_tabs_across_windows;
    let judge = |rig: &Rig| -> (Vec<&'static str>, String, String) {
        let (now, text) = look(rig);
        let (still, link) = linked(&rig.m[b].store.snapshot(), &wins);
        let away = [d, e].iter().any(|c| rig.m[*c].store.snapshot().tabs.values().any(|t| t.url == ELSEWHERE));
        let mut bad = Vec::new();
        if now.iter().all(|n| n[0] == 0) { bad.push("PAGE GONE"); } else {
            if now.iter().any(|n| n[0] > 1) { bad.push("PAGE TWICE IN A WINDOW"); }
            if now.iter().zip(&before).any(|(n, was)| n[0] < was[0]) { bad.push("PAGE MISSING IN A WINDOW"); }
            if shares && !still { bad.push("NOT LINKED"); }
        }
        if now.iter().any(|n| n[1] != 1) { bad.push("PIN NOT ONCE PER WINDOW"); }
        let _ = away;
        let there = on_others(rig);
        if there.iter().any(|n| *n > 1) { bad.push("PAGE TWICE ON ANOTHER COMPUTER"); }
        if there.iter().any(|n| *n == 0) && now.iter().any(|n| n[0] > 0) { bad.push("PAGE MISSING ON ANOTHER COMPUTER"); }
        if [d, e].iter().any(|c| pins_at(rig, *c, x) != 1) { bad.push("PIN NOT ONCE ON ANOTHER COMPUTER"); }
        (bad, text, link)
    };
    let (bad, after, after_link) = judge(&rig);
    turns(&rig, 10, &[2, 1, 0]);
    let more = look(&rig).1;
    for c in 0..3 { rig.restart(c); }
    turns(&rig, 8, &[2, 1, 0]);
    let same = wins.iter().all(|w| rig.m[b].store.snapshot().windows.contains_key(w));
    let (bad_end, end, end_link) = judge(&rig);
    let pins: Vec<usize> = (0..3).map(|c| pins_at(&rig, c, x)).collect();
    let verdict = if !did || !moved || before.iter().all(|n| n[0] == 0) || !same { "NOT REACHED".to_owned() } else if pins == [0, 0, 0] { "pin stays removed".to_owned() } else if bad.is_empty() && bad_end.is_empty() { "right".to_owned() } else if bad == bad_end { bad.join(" + ") } else { format!("{} THEN AFTER A RESTART {}", if bad.is_empty() { "right".into() } else { bad.join(" + ") }, if bad_end.is_empty() { "right".into() } else { bad_end.join(" + ") }) };
    let name = |c: usize| ["A", "B", "C"][c];
    format!("{verdict} | {} | {} | {many} windows | {} | {} | {} | {} | {} removes, {} brings it back, windows on {} | X LEFT {left:?} did {did} moved {moved} | START {start} | LINKED BEFORE {was} {before_link} | AFTER {after} | LINK {after_link} | 10 MORE {more} | RESTART {end} | LINK {end_link} | SHARES {shares}/{} | OTHERS {:?} | PINS {pins:?}", ["only A had X before", "old keys", "old keys, C changed a page", "A and B had X before"][kind], SHARING[mode], if asleep { "asleep" } else { "awake" }, if live == 0 { "used in the front window" } else { "used in the other window" }, ["sync off and on", "only offline"][route], ["loose row", "into Shelf", "Top App"][place], name(e), name(d), name(b), rig.m[b].store.snapshot().settings.share_tabs_across_windows, on_others(&rig))
}

#[test]
fn swindows_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for kind in 0..4 { for mode in 0..4 { for many in [2, 3] { for asleep in [false, true] { for live in 0..2 { for route in 0..2 { for place in 0..3 { for d in 0..3 { for e in 0..3 { if d != e { ways.push((kind, mode, many, asleep, live, route, place, d, e)); } } } } } } } } } }
    let rows: Vec<_> = ways.par_iter().map(|w| std::panic::catch_unwind(|| swindows_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7, w.8)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect();
    println!("CASE sum {} swindows rows", rows.len());
    for row in rows { println!("CASE swindows {row}"); }
}

impl Shared {
    fn removed_again(&self, e: usize, there: &[usize]) -> Result<Vec<Option<TabId>>, String> {
        let on: Vec<Option<TabId>> = (0..3).map(|c| self.rig.find(c, SPOTS[3])).collect();
        if there.iter().any(|c| on[*c].is_none()) { return Err("NOT REACHED second pin".into()); }
        for c in there { if let Some(tab) = &on[*c] { self.page(*c, tab, true); } }
        for _ in 0..4 {
            let Some(tab) = self.rig.find(e, SPOTS[3]) else { break };
            let loose = self.rig.m[e].store.snapshot().tabs[&tab].pin.is_some();
            full(&self.rig, e, if loose { Action::SetPin { tab, pin: None } } else { Action::RemoveFromGroups { tabs: vec![tab] } });
        }
        self.turns(6, there);
        if there.iter().any(|c| pins_at(&self.rig, *c, SPOTS[3]) != 0 || !self.rig.m[*c].store.snapshot().tabs.contains_key(on[*c].as_ref().unwrap())) { return Err("NOT REACHED second leftover tabs".into()); }
        for c in there {
            let s = self.rig.m[*c].store.snapshot();
            let tab = on[*c].as_ref().unwrap();
            let members = crate::adapters::pinned::pinned_members(&s);
            if s.tabs[tab].pin.is_some() || members.contains(tab) || s.tabs[tab].url != SPOTS[3] || !s.windows.values().any(|w| w.tab_ids.contains(tab)) { return Err("NOT REACHED second leftover as an ordinary tab".into()); }
        }
        Ok(on)
    }
    fn brought_back(&self, d: usize, e: usize, off: bool, names: &[&str]) -> bool {
        let moved = into(&self.rig, d, 3, names);
        if off { let _ = self.rig.m[d].engine.enter_phrase(&pstr(self.rig.folder.path()), &self.rig.m[e].words()); }
        self.cyc(d, 2);
        moved
    }
    fn tabs_at(&self, c: usize, url: &str) -> Vec<TabId> {
        let s = self.rig.m[c].store.snapshot();
        s.windows.keys().flat_map(|w| ordinary(&s, w, url)).collect()
    }
    fn first_return(&self, d: usize, e: usize, b: usize, off: bool, b_asleep: bool) -> Result<bool, String> {
        let there = [b, e];
        if off { self.rig.m[d].engine.stop(false); }
        let on = self.removed_by(e, &there)?;
        self.page(e, on[e].as_ref().unwrap(), false);
        let mut did = self.go(b, on[b].as_ref().unwrap(), Y_PAGE, b_asleep);
        self.turns(4, &there);
        did &= self.brought_back(d, e, off, &["Shelf"]);
        self.turns(10, &[2, 1, 0]);
        Ok(did)
    }
}

fn state_word(asleep: bool, who: &str) -> String { format!("{who} {}", if asleep { "asleep" } else { "awake" }) }

fn return_twice_row(kind: usize, d: usize, e: usize, off: bool, same: bool, first_asleep: bool, b_asleep: bool, e_asleep: bool) -> String {
    let b = 3 - d - e;
    let label = format!("{} | {} | {} | {} | {} | {} | {}", HAD[kind], who(d, e, b), if off { "sync off and on" } else { "only offline" }, if same { "the second time on the same page" } else { "the second time on another page" }, state_word(first_asleep, "first time"), state_word(b_asleep, "second time"), state_word(e_asleep, "other"));
    let me = match Shared::new(kind, [false; 3]) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let mut did = match me.first_return(d, e, b, off, first_asleep) { Ok(did) => did, Err(e) => return format!("{e} | {label}") };
    let first = me.tell();
    let there = [b, e];
    if off { me.rig.m[d].engine.stop(false); }
    let on = match me.removed_again(e, &there) { Ok(on) => on, Err(e) => return format!("{e} | {label} | FIRST {first}") };
    if e_asleep { me.page(e, on[e].as_ref().unwrap(), false); }
    did &= me.go(b, on[b].as_ref().unwrap(), if same { Y_PAGE } else { W_PAGE }, b_asleep);
    me.turns(4, &there);
    let start = me.tell();
    did &= me.brought_back(d, e, off, &["Case", "Team"]);
    me.turns(1, &there);
    let want: &[&str] = if same { &["X pin", "Y tab", "Y tab"] } else { &["X pin", "Y tab", "W tab"] };
    format!("{} | FIRST {first}", me.finish(did, start, want, label))
}

const KNOWS: [&str; 4] = ["all know W", "the one that brings it back doesn't know W", "the other doesn't know W", "the goer doesn't know W"];

fn next_key_row(kind: usize, d: usize, e: usize, off: bool, knows: usize, b_asleep: bool, e_asleep: bool) -> String {
    let b = 3 - d - e;
    let label = format!("{} | {} | {} | {} | {} | {}", HAD[kind], who(d, e, b), if off { "sync off and on" } else { "only offline" }, KNOWS[knows], state_word(b_asleep, "goer"), state_word(e_asleep, "other"));
    let me = match Shared::new(kind, [false; 3]) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let mut did = match me.first_return(d, e, b, off, true) { Ok(did) => did, Err(e) => return format!("{e} | {label}") };
    let first = me.tell();
    let there = [b, e];
    let (Some(y_b), Some(y_e)) = (me.tabs_at(b, Y_PAGE).first().cloned(), me.tabs_at(e, Y_PAGE).first().cloned()) else { return format!("NO PAGE Y AFTER THE FIRST TIME | {label} | FIRST {first}") };
    me.page(b, &y_b, !b_asleep);
    me.page(e, &y_e, !e_asleep);
    if knows == 0 { did &= me.go(b, &y_b, W_PAGE, b_asleep); me.turns(6, &[2, 1, 0]); }
    if off { me.rig.m[d].engine.stop(false); }
    if knows == 1 { did &= me.go(b, &y_b, W_PAGE, b_asleep); me.turns(6, &there); }
    let on = match me.removed_again(e, &there) { Ok(on) => on, Err(e) => return format!("{e} | {label} | FIRST {first}") };
    me.page(e, on[e].as_ref().unwrap(), !e_asleep);
    did &= me.go(b, on[b].as_ref().unwrap(), Y_PAGE, b_asleep);
    me.turns(4, &there);
    if knows == 2 { did &= me.go(b, &y_b, W_PAGE, b_asleep); }
    if knows == 3 { did &= me.go(e, &y_e, W_PAGE, e_asleep); }
    let start = me.tell();
    did &= me.brought_back(d, e, off, &["Case", "Team"]);
    let (one, two) = if knows == 3 { (b, e) } else { (e, b) };
    me.cyc(one, 2);
    me.cyc(two, 1);
    format!("{} | FIRST {first}", me.finish(did, start, &["X pin", "Y tab", "W tab"], label))
}

const LEFT_THEN: [&str; 3] = ["nothing more", "one of the two is closed", "one of the two goes on to W"];

fn left_twice_row(kind: usize, d: usize, e: usize, off: bool, then: usize, b_asleep: bool, e_asleep: bool) -> String {
    let b = 3 - d - e;
    let label = format!("{} | {} | {} | {} | {} | {}", HAD[kind], who(d, e, b), if off { "sync off and on" } else { "only offline" }, LEFT_THEN[then], state_word(b_asleep, "goer"), state_word(e_asleep, "other"));
    let me = match Shared::new(kind, [false; 3]) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let mut did = match me.first_return(d, e, b, off, b_asleep) { Ok(did) => did, Err(e) => return format!("{e} | {label}") };
    let first = me.tell();
    let there = [b, e];
    if off { me.rig.m[d].engine.stop(false); }
    let on = match me.removed_again(e, &there) { Ok(on) => on, Err(e) => return format!("{e} | {label} | FIRST {first}") };
    if e_asleep { me.page(e, on[e].as_ref().unwrap(), false); }
    did &= me.go(b, on[b].as_ref().unwrap(), Y_PAGE, b_asleep);
    me.turns(4, &there);
    did &= me.brought_back(d, e, off, &["Case", "Team"]);
    me.turns(12, &[2, 1, 0]);
    let start = me.tell();
    let two = me.tabs_at(b, Y_PAGE);
    if two.len() != 2 { return format!("PAGE Y {} TIMES INSTEAD OF TWICE | {label} | START {start} | FIRST {first}", two.len()); }
    let same = { let s = me.rig.m[b].store.snapshot(); s.tabs[&two[0]].pin_key() == s.tabs[&two[1]].pin_key() };
    let want: &[&str] = match then {
        0 => &["X pin", "Y tab", "Y tab"],
        1 => { did &= full(&me.rig, b, Action::CloseTabs { tabs: vec![two[0].clone()], last_closes_window: false }); &["X pin", "Y tab"] }
        _ => { did &= me.go(b, &two[0], W_PAGE, b_asleep); &["X pin", "Y tab", "W tab"] }
    };
    format!("{} | FIRST {first} | ONE KEY {same}", me.finish(did, start, want, label))
}

const AGAIN: [&str; 3] = ["the watcher restarts", "the remover restarts", "both restart"];

fn restart_pin_row(kind: usize, d: usize, e: usize, own: bool, between: bool, which: usize, d_asleep: bool, e_asleep: bool) -> String {
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} removes, {} pins it again, {} watches | {} | {} | {} | {} | {}", HAD[kind], n[e], n[b], n[d], if own { "after going on to Y, the remover is on Z" } else { "after going on to Y" }, if between { "sync in between" } else { "no sync in between" }, AGAIN[which], state_word(d_asleep, "watcher"), state_word(e_asleep, "remover"));
    let mut me = match Shared::new(kind, [false; 3]) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let on = match me.removed_by(e, &[b, e, d]) { Ok(on) => on, Err(e) => return format!("{e} | {label}") };
    let (on_b, on_d, on_e) = (on[b].clone().unwrap(), on[d].clone().unwrap(), on[e].clone().unwrap());
    if which != 1 { me.rig.restart(d); }
    if which != 0 { me.rig.restart(e); }
    me.turns(2, &[b, e, d]);
    if ![(d, &on_d), (e, &on_e)].iter().all(|(c, tab)| me.rig.m[*c].store.snapshot().tabs.contains_key(*tab)) { return format!("NOT REACHED tab after the restart | {label}"); }
    me.page(d, &on_d, !d_asleep);
    me.page(e, &on_e, !e_asleep);
    let mut did = me.go(b, &on_b, Y_PAGE, false);
    if own { did &= me.go(e, &on_e, Z_PAGE, e_asleep); }
    if between { me.turns(6, &[b, e, d]); }
    let start = me.tell();
    did &= full(&me.rig, b, Action::SetPin { tab: on_b.clone(), pin: Some(TabPin::Row) });
    me.cyc(b, 2);
    me.cyc(e, 1);
    me.cyc(d, 1);
    let want: &[&str] = if own { &["Y pin", "Z tab"] } else { &["Y pin"] };
    me.finish(did, start, want, label)
}

#[test]
fn return_twice_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..4 { for (d, e) in roles() { for off in [false, true] { for s in [false, true] { for f in [false, true] { for x in [false, true] { for y in [false, true] { ways.push((k, d, e, off, s, f, x, y)); } } } } } } }
    show_rows("return", ways.par_iter().map(|w| std::panic::catch_unwind(|| return_twice_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn next_key_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..4 { for (d, e) in roles() { for off in [false, true] { for o in 0..4 { for x in [false, true] { for y in [false, true] { ways.push((k, d, e, off, o, x, y)); } } } } } }
    show_rows("next", ways.par_iter().map(|w| std::panic::catch_unwind(|| next_key_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn left_twice_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..4 { for (d, e) in roles() { for off in [false, true] { for o in 0..3 { for x in [false, true] { for y in [false, true] { ways.push((k, d, e, off, o, x, y)); } } } } } }
    show_rows("left", ways.par_iter().map(|w| std::panic::catch_unwind(|| left_twice_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn restart_pin_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..4 { for (d, e) in roles() { for own in [false, true] { for between in [false, true] { for r in 0..3 { for x in [false, true] { for y in [false, true] { ways.push((k, d, e, own, between, r, x, y)); } } } } } } }
    show_rows("restart", ways.par_iter().map(|w| std::panic::catch_unwind(|| restart_pin_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

const CLOSED: [&str; 3] = ["closed only on the goer", "closed only on the one that brings it back", "closed only on the other"];

fn closed_key_row(kind: usize, d: usize, e: usize, off: bool, closer: usize, on_w: bool, goer_first: bool, asleep: bool) -> String {
    let b = 3 - d - e;
    let label = format!("{} | {} | {} | {} | {} | {} | {}", HAD[kind], who(d, e, b), if off { "sync off and on" } else { "only offline" }, CLOSED[closer], if on_w { "the earlier tab is on W" } else { "the earlier tab is still on Y" }, if goer_first { "the goer syncs first" } else { "the other syncs first" }, if asleep { "asleep" } else { "awake" });
    let me = match Shared::new(kind, [false; 3]) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let mut did = match me.first_return(d, e, b, off, true) { Ok(did) => did, Err(e) => return format!("{e} | {label}") };
    let first = me.tell();
    let there = [b, e];
    if (0..3).any(|c| me.tabs_at(c, Y_PAGE).len() != 1) { return format!("NOT ONE PAGE Y AFTER THE FIRST TIME | {label} | FIRST {first}"); }
    let mut early: Vec<TabId> = (0..3).map(|c| me.tabs_at(c, Y_PAGE)[0].clone()).collect();
    if on_w {
        did &= me.go(b, &early[b], W_PAGE, true);
        me.turns(6, &[2, 1, 0]);
        if (0..3).any(|c| me.tabs_at(c, W_PAGE).len() != 1) { return format!("NOT REACHED W everywhere | {label} | FIRST {first}"); }
        early = (0..3).map(|c| me.tabs_at(c, W_PAGE)[0].clone()).collect();
    }
    if off { me.rig.m[d].engine.stop(false); }
    let on = match me.removed_again(e, &there) { Ok(on) => on, Err(e) => return format!("{e} | {label} | FIRST {first}") };
    me.page(e, on[e].as_ref().unwrap(), !asleep);
    did &= me.go(b, on[b].as_ref().unwrap(), Y_PAGE, asleep);
    me.turns(4, &there);
    let at = [b, d, e][closer];
    did &= full(&me.rig, at, Action::CloseTabs { tabs: vec![early[at].clone()], last_closes_window: false });
    did &= !me.rig.m[at].store.snapshot().tabs.contains_key(&early[at]);
    let start = me.tell();
    did &= me.brought_back(d, e, off, &["Case", "Team"]);
    let (one, two) = if goer_first { (b, e) } else { (e, b) };
    me.cyc(one, 2);
    me.cyc(two, 1);
    format!("{} | FIRST {first}", me.finish(did, start, &["X pin", "Y tab"], label))
}

#[test]
fn closed_key_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..4 { for (d, e) in roles() { for off in [false, true] { for o in 0..3 { for x in [false, true] { for y in [false, true] { for z in [false, true] { ways.push((k, d, e, off, o, x, y, z)); } } } } } } }
    show_rows("closed", ways.par_iter().map(|w| std::panic::catch_unwind(|| closed_key_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

const NEVER: [&str; 3] = ["pinned without going on", "pinned after going on to Y", "pinned after going on to Y, another one is on Z"];
const PLACES: [&str; 3] = ["as a row", "into Shelf", "as a Top App"];
const NEVER_THEN: [&str; 6] = ["nothing more", "removed and brought back, only offline", "removed and brought back, sync off and on", "the others restart just before the pin arrives", "the others turn sync off and on just before the pin arrives", "open tabs were only just turned on"];

fn never_row(kind: usize, d: usize, e: usize, page: usize, between: bool, d_asleep: bool, e_asleep: bool, place: usize, by_goer: bool, then: usize) -> String {
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} pins, {} is the other, {} watches | {} | {} | {} | {} | {} | {} | {}", HAD[kind], n[b], n[e], n[d], NEVER[page], if between { "sync in between" } else { "no sync in between" }, state_word(d_asleep, "watcher"), state_word(e_asleep, "other"), PLACES[place], if by_goer { "opened by the one that pins" } else { "opened by the other" }, NEVER_THEN[then]);
    let mut me = match if then == 5 { Ok(Shared::plain(kind, [false; 3])) } else { Shared::new(kind, [false; 3]) } { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let opener = if by_goer { b } else { e };
    let Some(window) = me.rig.windows(opener).first().cloned() else { return format!("NOT REACHED window | {label}") };
    if !full(&me.rig, opener, Action::NewTab { window, tab: NewTab { url: Some(N_PAGE.into()), background: true, ..NewTab::default() } }) { return format!("NOT REACHED new tab | {label}"); }
    if then == 5 {
        if !me.switch_on() { return format!("NOT REACHED switching on | {label}"); }
        for _ in 0..8 { if me.on_everywhere() && (0..3).all(|c| me.tabs_at(c, N_PAGE).len() == 1) { break; } me.turns(1, &[0, 1, 2]); }
    } else { me.turns(6, &[opener, 2, 1, 0]); }
    if (0..3).any(|c| me.tabs_at(c, N_PAGE).len() != 1) { return format!("NOT REACHED one shared tab | {label} | {}", me.tell()); }
    let shared: Vec<TabId> = (0..3).map(|c| me.tabs_at(c, N_PAGE)[0].clone()).collect();
    let one_key = { let key = |c: usize| me.rig.m[c].store.snapshot().tabs[&shared[c]].pin_key().to_owned(); key(0) == key(1) && key(1) == key(2) };
    if !one_key { return format!("NOT REACHED one key | {label}"); }
    me.page(d, &shared[d], !d_asleep);
    me.page(e, &shared[e], !e_asleep);
    let mut did = true;
    if page > 0 { did &= me.go(b, &shared[b], Y_PAGE, false); }
    if page == 2 { did &= me.go(e, &shared[e], Z_PAGE, e_asleep); }
    if between { me.turns(6, &[b, e, d]); }
    let start = me.tell();
    let tab = shared[b].clone();
    did &= match place {
        0 => full(&me.rig, b, Action::SetPin { tab, pin: Some(TabPin::Row) }),
        1 => group_named(&me.rig, b, &["Shelf"]).is_some_and(|group| full(&me.rig, b, Action::SetPin { tab: tab.clone(), pin: Some(TabPin::Row) }) && full(&me.rig, b, Action::DropIntoGroup { group, tabs: vec![tab] })),
        _ => full(&me.rig, b, Action::SetPin { tab, pin: Some(TabPin::TILE) }),
    };
    let home = me.rig.m[b].store.snapshot().tabs.get(&shared[b]).map(|t| t.pin_home().to_owned()).unwrap_or_default();
    let Some(pinned) = letter(&home) else { return format!("NOT REACHED home {home} | {label}") };
    let words = me.rig.m[b].words();
    if then == 4 { for c in [e, d] { me.rig.m[c].engine.stop(false); } }
    me.cyc(b, 2);
    if then == 3 { for (c, asleep) in [(d, d_asleep), (e, e_asleep)] { me.rig.restart(c); me.page(c, &shared[c], !asleep); } }
    if then == 4 { for c in [e, d] { let _ = me.rig.m[c].engine.enter_phrase(&pstr(me.rig.folder.path()), &words); } }
    me.cyc(e, 1);
    me.cyc(d, 1);
    let pin = format!("{pinned} pin");
    let mut want: Vec<&str> = vec!["X pin", pin.as_str()];
    if page == 2 && pinned != "Z" { want.push("Z tab"); }
    if then == 0 || then > 2 { return me.finish(did, start, &want, label); }
    me.turns(10, &[2, 1, 0]);
    let first = me.tell();
    let there = [b, e];
    if (0..3).any(|c| pins_at(&me.rig, c, &home) != 1) { return format!("NOT REACHED the pin everywhere | {label} | FIRST {first}"); }
    if then == 2 { me.rig.m[d].engine.stop(false); }
    let on: Vec<TabId> = (0..3).filter_map(|c| me.rig.find(c, &home)).collect();
    if on.len() != 3 { return format!("NOT REACHED the pins | {label} | FIRST {first}"); }
    for c in there { me.page(c, &on[c], true); }
    for _ in 0..4 {
        let Some(tab) = me.rig.find(e, &home) else { break };
        let loose = me.rig.m[e].store.snapshot().tabs[&tab].pin.is_some();
        full(&me.rig, e, if loose { Action::SetPin { tab, pin: None } } else { Action::RemoveFromGroups { tabs: vec![tab] } });
    }
    me.turns(6, &there);
    for c in there {
        let s = me.rig.m[c].store.snapshot();
        let members = crate::adapters::pinned::pinned_members(&s);
        if !s.tabs.get(&on[c]).is_some_and(|t| t.pin.is_none() && !members.contains(&t.id)) || pins_at(&me.rig, c, &home) != 0 { return format!("NOT REACHED leftover tabs | {label} | FIRST {first}"); }
    }
    if e_asleep { me.page(e, &on[e], false); }
    did &= me.go(b, &on[b], W_PAGE, e_asleep);
    me.turns(4, &there);
    let start = me.tell();
    let back = me.rig.find(d, &home).zip(group_named(&me.rig, d, &["Case", "Team"]));
    did &= back.is_some_and(|(tab, group)| {
        if me.rig.m[d].store.snapshot().group_of(tab.as_str()).is_some() { full(&me.rig, d, Action::RemoveFromGroups { tabs: vec![tab.clone()] }); }
        full(&me.rig, d, Action::DropIntoGroup { group: group.clone(), tabs: vec![tab.clone()] }) && me.rig.m[d].store.snapshot().group_of(tab.as_str()).is_some_and(|g| g.id == group)
    });
    if then == 2 { let _ = me.rig.m[d].engine.enter_phrase(&pstr(me.rig.folder.path()), &me.rig.m[e].words()); }
    me.cyc(d, 2);
    me.turns(1, &there);
    want.push("W tab");
    format!("{} | FIRST {first}", me.finish(did, start, &want, label))
}

fn never_ways(then: &[usize]) -> Vec<(usize, usize, usize, usize, bool, bool, bool, usize, bool, usize)> {
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in roles() { for p in 0..3 { for between in [false, true] { for x in [false, true] { for y in [false, true] { for l in 0..3 { for o in [false, true] { for t in then { ways.push((k, d, e, p, between, x, y, l, o, *t)); } } } } } } } } }
    ways
}

fn never_rows(then: &[usize]) {
    use rayon::prelude::*;
    show_rows("never", never_ways(then).par_iter().map(|w| std::panic::catch_unwind(|| never_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7, w.8, w.9)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn never_pinned_table() { never_rows(&[0]); }

#[test]
fn never_returned_table() { never_rows(&[1, 2]); }

#[test]
fn never_cold_table() { never_rows(&[3, 4]); }

const LEAVES: [&str; 3] = ["the goer leaves", "the other leaves", "both leave"];

fn rejoin_row(kind: usize, d: usize, e: usize, off: bool, who_leaves: usize, across: bool, b_asleep: bool, e_asleep: bool) -> String {
    let b = 3 - d - e;
    let label = format!("{} | {} | {} | {} | {} | {} | {}", HAD[kind], who(d, e, b), if off { "sync off and on" } else { "only offline" }, LEAVES[who_leaves], if across { "sync is off while the pin comes back" } else { "sync off and on before the pin comes back" }, state_word(b_asleep, "goer"), state_word(e_asleep, "other"));
    let me = match Shared::new(kind, [false; 3]) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let there = [b, e];
    let (path, words) = (pstr(me.rig.folder.path()), me.rig.m[d].words());
    if off { me.rig.m[d].engine.stop(false); }
    let on = match me.removed_by(e, &there) { Ok(on) => on, Err(e) => return format!("{e} | {label}") };
    let (on_b, on_e) = (on[b].clone().unwrap(), on[e].clone().unwrap());
    me.page(e, &on_e, false);
    let mut did = me.go(b, &on_b, Y_PAGE, b_asleep);
    me.turns(4, &there);
    me.page(e, &on_e, !e_asleep);
    let start = me.tell();
    let leaving: Vec<usize> = match who_leaves { 0 => vec![b], 1 => vec![e], _ => vec![b, e] };
    for c in &leaving { me.rig.m[*c].engine.stop(false); }
    if !across { for c in &leaving { let _ = me.rig.m[*c].engine.enter_phrase(&path, &words); } me.turns(3, &there); }
    did &= into(&me.rig, d, 3, &["Shelf"]);
    if off { let _ = me.rig.m[d].engine.enter_phrase(&path, &words); }
    me.cyc(d, 2);
    if across { for c in &leaving { let _ = me.rig.m[*c].engine.enter_phrase(&path, &words); } }
    me.turns(1, &there);
    me.finish(did, start, &["X pin", "Y tab"], label)
}

#[test]
fn rejoin_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..4 { for (d, e) in roles() { for off in [false, true] { for l in 0..3 { for a in [false, true] { for x in [false, true] { for y in [false, true] { ways.push((k, d, e, off, l, a, x, y)); } } } } } } }
    show_rows("rejoin", ways.par_iter().map(|w| std::panic::catch_unwind(|| rejoin_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn never_just_on_table() { never_rows(&[5]); }

const ALMOST: [(&str, &str); 3] = [("a slash at the end", S_PAGE), ("#part", P_PAGE), ("?x=1", Q_PAGE)];
const STEP: [&str; 3] = ["the other's own tab has it", "the goer's last step has it, not sent yet", "both are on the same address"];

fn almost_row(kind: usize, d: usize, e: usize, off: bool, near: usize, step: usize, b_asleep: bool, e_asleep: bool) -> String {
    let b = 3 - d - e;
    let label = format!("{} | {} | {} | {} | {} | {} | {}", HAD[kind], who(d, e, b), if off { "sync off and on" } else { "only offline" }, ALMOST[near].0, STEP[step], state_word(b_asleep, "goer"), state_word(e_asleep, "other"));
    let me = match Shared::new(kind, [false; 3]) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let there = [b, e];
    if off { me.rig.m[d].engine.stop(false); }
    let on = match me.removed_by(e, &there) { Ok(on) => on, Err(e) => return format!("{e} | {label}") };
    let (on_b, on_e) = (on[b].clone().unwrap(), on[e].clone().unwrap());
    me.page(e, &on_e, false);
    let mut did = me.go(b, &on_b, Y_PAGE, b_asleep);
    me.turns(4, &there);
    match step { 0 => did &= me.go(e, &on_e, ALMOST[near].1, e_asleep), 1 => { me.page(e, &on_e, !e_asleep); did &= me.go(b, &on_b, ALMOST[near].1, b_asleep); } _ => me.page(e, &on_e, !e_asleep) }
    let start = me.tell();
    did &= me.bring_back(d, e, off);
    me.turns(1, &there);
    me.finish(did, start, &["X pin", "Y tab"], label)
}

fn almost_windows_row(kind: usize, d: usize, e: usize, near: usize, step: usize, asleep: bool, front: bool) -> String {
    let b = 3 - d - e;
    let label = format!("{} | {} | {} | {} | {} | {}", HAD[kind], who(d, e, b), ALMOST[near].0, ["one window's copy has it", "both copies are on the same address"][step], if asleep { "asleep" } else { "awake" }, if front { "the front window's copy has Y" } else { "the other window's copy has Y" });
    let me = match Shared::new(kind, [false; 3]) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let set = ardia_state::settings::SettingsPatch::new().set("shareTabsAcrossWindows", true);
    if !full(&me.rig, b, Action::UpdateSettings { patch: set, from_sync: false }) { return format!("NOT REACHED sharing | {label}"); }
    while me.rig.windows(b).len() < 2 { open_win(&me.rig.m[b].store, &me.rig.p[b], Some("https://front2.example/")); }
    me.turns(6, &[2, 1, 0]);
    let there = [b, e];
    let wins = me.rig.windows(b);
    let on = match me.removed_by(e, &there) { Ok(on) => on, Err(e) => return format!("{e} | {label}") };
    let on_b = make_live(&me.rig.m[b].store, on[b].as_ref().unwrap());
    let mut did = me.go(b, &on_b, Y_PAGE, asleep);
    me.turns(4, &there);
    let copies = |url: &str| -> Vec<Vec<TabId>> { let s = me.rig.m[b].store.snapshot(); wins.iter().map(|w| ordinary(&s, w, url)).collect() };
    let have = copies(Y_PAGE);
    if have.iter().any(|w| w.len() != 1) { return format!("NOT REACHED one copy in each window {:?} | {label} | {}", have.iter().map(Vec::len).collect::<Vec<_>>(), me.tell()); }
    let _ = me.rig.m[b].store.edit(|s| {
        let mut next = s.clone();
        for w in &have { if let Some(t) = std::sync::Arc::make_mut(&mut next.tabs).get_mut(&w[0]) { let t = std::sync::Arc::make_mut(t); if asleep || t.page.has_page() == false { t.page = ardia_state::model::TabPage::IDLE; } } }
        if step == 0 { let other = &have[usize::from(front)][0]; if let Some(t) = std::sync::Arc::make_mut(&mut next.tabs).get_mut(other) { std::sync::Arc::make_mut(t).url = ALMOST[near].1.into(); } }
        Some((next, ()))
    });
    let count = || -> Vec<usize> { let (y, n) = (copies(Y_PAGE), copies(ALMOST[near].1)); (0..wins.len()).map(|w| y[w].len() + n[w].len()).collect() };
    let (start, before) = (me.tell(), count());
    did &= me.bring_back(d, e, false);
    me.turns(14, &[2, 1, 0]);
    let after = count();
    let pins: Vec<usize> = { let s = me.rig.m[b].store.snapshot(); wins.iter().map(|w| window_pins(&s, w, SPOTS[3])).collect() };
    let verdict = if !did { "NOT REACHED step" } else if after.iter().all(|n| *n == 0) { "PAGE GONE" } else if after.iter().any(|n| *n > 1) { "PAGE TWICE IN A WINDOW" } else if after.iter().any(|n| *n == 0) { "PAGE MISSING IN A WINDOW" } else if pins.iter().any(|n| *n != 1) { "PIN NOT ONCE PER WINDOW" } else { "right" };
    format!("{verdict} | {label} | BEFORE {before:?} | AFTER {after:?} | PINS {pins:?} | START {start} | END {} | RULE {:?}", me.tell(), me.hits.borrow())
}

#[test]
fn almost_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..4 { for (d, e) in roles() { for off in [false, true] { for n in 0..3 { for s in 0..3 { for x in [false, true] { for y in [false, true] { ways.push((k, d, e, off, n, s, x, y)); } } } } } } }
    show_rows("almost", ways.par_iter().map(|w| std::panic::catch_unwind(|| almost_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn almost_windows_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..4 { for (d, e) in roles() { for n in 0..3 { for s in 0..2 { for x in [false, true] { for f in [false, true] { ways.push((k, d, e, n, s, x, f)); } } } } } }
    show_rows("awin", ways.par_iter().map(|w| std::panic::catch_unwind(|| almost_windows_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

thread_local! { static GAVE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

pub(crate) fn note_given() { GAVE.with(|g| g.set(g.get() + 1)); }

fn given() -> usize { GAVE.with(|g| g.get()) }

const OWN: [&str; 5] = ["only A had X before", "old keys", "old keys, C changed a page", "A and B had X before", "all three had X before"];
const DUP_CASE: [&str; 13] = ["awake", "asleep", "on another page", "closed", "pinned again by hand", "went to another page and came back", "same page without the slash", "a second tab opened by hand", "old tab on another page, a second one opened by hand", "old tab closed, another one opened by hand", "Ardia restarts in between", "another tab already has the key", "removed and brought back twice"];
const DUP_ROUTE: [&str; 3] = ["sync off, then the move, then on", "the move, then sync off and on", "only offline"];
const DUP_BACK: [&str; 4] = ["into Shelf", "as a Top App", "as a loose row", "into Shelf with its own new address"];

fn dup_start(kind: usize, on: bool) -> Result<Shared, String> {
    GAVE.with(|g| g.set(0));
    let me = if kind < 4 { Shared::plain(kind, [false; 3]) } else {
        ardia_state::store::set_ticks(0);
        let real = ardia_state::store::now_ms();
        ardia_state::store::set_ticks(real);
        let m: Vec<Mac> = (0..3).map(|n| mac(&format!("pc-{n}"))).collect();
        let p: Vec<ProfileId> = m.iter().map(|_| default_profile()).collect();
        let rig = Rig { folder: tmp(), m, p, away: vec![false; 3] };
        for c in 0..3 { folders_on(&rig.m[c], &rig.p[c], &[(SPOTS[4], "Case", None), (SPOTS[1], "Shelf", None)]); rig.pin(c, SPOTS[3], "row"); }
        let path = pstr(rig.folder.path());
        rig.m[0].engine.turn_on(&path).unwrap();
        rig.m[0].cycles(2);
        let me = Shared { rig, old: [false; 3], hits: Default::default(), _first: tmp() };
        for c in [1, 2] { me.rig.m[c].engine.enter_phrase(&path, &me.rig.m[0].words()).unwrap(); me.turns(2, &[2, 1, 0]); }
        me.turns(8, &[2, 1, 0]);
        me
    };
    if on {
        if !me.switch_on() { return Err("NOT REACHED switching on".into()); }
        me.turns(8, &[2, 1, 0]);
        if !me.on_everywhere() { return Err("NOT REACHED on everywhere".into()); }
    }
    if (0..3).any(|c| pins_at(&me.rig, c, SPOTS[3]) != 1) { return Err("NOT REACHED one pin on each".into()); }
    Ok(me)
}

fn dup_page(url: &str) -> Option<String> {
    let same = |a: &str| ardia_state::actions::same_address(a, url);
    if same(SPOTS[3]) { Some(if url == SPOTS[3] { "X".into() } else { "X(no slash)".into() }) } else if same(Y_PAGE) { Some("Y".into()) } else if same(Z_PAGE) { Some("Z".into()) } else { None }
}

struct DupTab { page: String, pin: Option<String>, home: String, id: TabId, key: String, window: WindowId }

fn dup_tabs(me: &Shared, c: usize) -> Vec<DupTab> {
    let s = me.rig.m[c].store.snapshot();
    let members = crate::adapters::pinned::pinned_members(&s);
    let mut all: Vec<DupTab> = s.tabs.values().filter(|t| t.profile_id == me.rig.p[c]).filter_map(|t| {
        let is_pin = t.pin.is_some() || members.contains(&t.id);
        let (page, home) = (dup_page(&t.url), dup_page(t.pin_home()));
        if page.is_none() && !(is_pin && home.is_some()) { return None; }
        let place = is_pin.then(|| match (&t.pin, s.group_of(t.id.as_str())) { (_, Some(g)) => format!("in {}", g.name), (Some(p), None) if p.is_tile() => "Top App".to_owned(), _ => "row".to_owned() });
        Some(DupTab { page: page.unwrap_or_else(|| "?".into()), pin: place, home: home.unwrap_or_else(|| "?".into()), id: t.id.clone(), key: t.pin_key().to_owned(), window: t.window_id.clone() })
    }).collect();
    all.sort_by_key(|t| (t.pin.is_none(), t.page.clone(), t.id.to_string()));
    all
}

fn dup_tell(me: &Shared, marks: &[(usize, TabId, &str)]) -> String {
    (0..3).map(|c| {
        let all: Vec<String> = dup_tabs(me, c).iter().map(|t| {
            let mark = marks.iter().find(|(n, id, _)| *n == c && *id == t.id).map_or(String::new(), |m| format!(" ({})", m.2));
            match &t.pin { Some(place) if t.home == t.page => format!("{} pin {place}{mark}", t.home), Some(place) => format!("{} pin showing {} {place}{mark}", t.home, t.page), None => format!("{} tab{mark}", t.page) }
        }).collect();
        if all.is_empty() { "-".to_owned() } else { all.join("+") }
    }).collect::<Vec<_>>().join(" / ")
}

fn dup_remove(me: &Shared, e: usize) {
    for _ in 0..4 {
        let Some(tab) = me.rig.find(e, SPOTS[3]) else { break };
        let loose = me.rig.m[e].store.snapshot().tabs[&tab].pin.is_some();
        full(&me.rig, e, if loose { Action::SetPin { tab, pin: None } } else { Action::RemoveFromGroups { tabs: vec![tab] } });
    }
}

fn dup_hand(me: &Shared, b: usize) -> Option<TabId> {
    let window = me.rig.windows(b).first().cloned()?;
    let known: Vec<TabId> = dup_tabs(me, b).into_iter().map(|t| t.id).collect();
    if !full(&me.rig, b, Action::NewTab { window, tab: NewTab { url: Some(SPOTS[3].into()), background: true, ..NewTab::default() } }) { return None; }
    dup_tabs(me, b).into_iter().map(|t| t.id).find(|id| !known.contains(id))
}

fn dup_return(me: &Shared, d: usize, e: usize, route: usize, back: usize, second: bool) -> bool {
    let Some(tab) = me.rig.find(d, SPOTS[3]) else { return false };
    let want_tab = tab.clone();
    let moved = match back {
        1 => full(&me.rig, d, Action::SetPin { tab, pin: Some(TabPin::TILE) }),
        2 => into(&me.rig, d, 3, &["Shelf"]) && loosened(&me.rig, d, 3),
        3 => into(&me.rig, d, 3, &["Shelf"]) && full(&me.rig, d, Action::SetPinnedUrl { tab, url: Some(Z_PAGE.into()) }),
        _ => into(&me.rig, d, 3, if second { &["Case", "Team"] } else { &["Shelf"] }),
    };
    want_from(&me.rig, d, &want_tab);
    if route == 1 { me.rig.m[d].engine.stop(false); }
    if route < 2 { let _ = me.rig.m[d].engine.enter_phrase(&pstr(me.rig.folder.path()), &me.rig.m[e].words()); }
    moved
}

fn dup_row(kind: usize, d: usize, e: usize, route: usize, back: usize, case: usize, on: bool) -> String {
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} removes, {} brings it back, {} watches | {} | {} | {} | {}", OWN[kind], n[e], n[d], n[b], DUP_ROUTE[route], DUP_BACK[back], DUP_CASE[case], if on { "All Open Tabs synced" } else { "open tabs not synced" });
    let mut me = match dup_start(kind, on) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let there = [b, e];
    let own_key = |me: &Shared, c: usize| dup_tabs(me, c).iter().any(|t| t.pin.is_some() && t.key != t.id.to_string());
    let differs = own_key(&me, b);
    let mut marks: Vec<(usize, TabId, &str)> = Vec::new();
    let mut did = true;
    for round in 0..(if case == 12 { 2 } else { 1 }) {
        if route == 0 { me.rig.m[d].engine.stop(false); }
        let (Some(on_b), Some(on_e)) = (me.rig.find(b, SPOTS[3]), me.rig.find(e, SPOTS[3])) else { return format!("NOT REACHED pin in round {round} | {label} | {}", dup_tell(&me, &marks)) };
        let key = me.rig.m[b].store.snapshot().tabs[&on_b].pin_key().to_owned();
        me.page(b, &on_b, true);
        me.page(e, &on_e, true);
        dup_remove(&me, e);
        me.turns(4, &there);
        let left = me.rig.m[b].store.snapshot().tabs.contains_key(&on_b) && pins_at(&me.rig, b, SPOTS[3]) == 0 && pins_at(&me.rig, e, SPOTS[3]) == 0;
        if !left { return format!("NOT REACHED leftover tab in round {round} | {label} | {}", dup_tell(&me, &marks)); }
        marks.retain(|m| m.2 != "old");
        marks.push((b, on_b.clone(), "old"));
        let shut = |me: &Shared| full(&me.rig, b, Action::CloseTabs { tabs: vec![on_b.clone()], last_closes_window: false });
        let mut hand = |me: &Shared| dup_hand(me, b).map(|id| { marks.push((b, id.clone(), "by hand")); id });
        match case {
            1 => me.page(b, &on_b, false),
            2 => did &= me.go(b, &on_b, Y_PAGE, false),
            3 => did &= shut(&me),
            4 => did &= full(&me.rig, b, Action::SetPin { tab: on_b.clone(), pin: Some(TabPin::Row) }),
            5 => { did &= me.go(b, &on_b, Y_PAGE, false); me.turns(2, &there); did &= me.go(b, &on_b, SPOTS[3], false); }
            6 => did &= me.go(b, &on_b, SPOTS[3].trim_end_matches('/'), false),
            7 => did &= hand(&me).is_some(),
            8 => { did &= hand(&me).is_some(); did &= me.go(b, &on_b, Y_PAGE, false); }
            9 => { did &= hand(&me).is_some(); did &= shut(&me); }
            10 => { me.rig.restart(b); me.page(b, &on_b, true); }
            11 => match hand(&me) { Some(tab) => { let _ = me.rig.m[b].store.edit(|s| { let mut next = s.clone(); if let Some(t) = std::sync::Arc::make_mut(&mut next.tabs).get_mut(&tab) { std::sync::Arc::make_mut(t).pin_key = Some(key.clone()); } Some((next, ())) }); } None => did = false },
            _ => {}
        }
        me.turns(4, &there);
        if round == 0 && case == 12 { did &= dup_return(&me, d, e, route, back, false); me.turns(12, &[2, 1, 0]); }
        if case == 12 && round == 0 { marks.push((b, on_b, "first round")); }
    }
    let start = dup_tell(&me, &marks);
    did &= dup_return(&me, d, e, route, back, case == 12);
    me.cyc(d, 2);
    me.turns(1, &there);
    let now = dup_tell(&me, &marks);
    me.turns(3, &[2, 1, 0]);
    let soon = dup_tell(&me, &marks);
    me.turns(12, &[2, 1, 0]);
    let later = dup_tell(&me, &marks);
    let judge = |me: &Shared| -> Vec<&'static str> {
        let home = if back == 3 { "Z" } else { "X" };
        let all: Vec<Vec<DupTab>> = (0..3).map(|c| dup_tabs(me, c)).collect();
        let pins = |c: usize| all[c].iter().filter(|t| t.pin.is_some()).count();
        let tabs = |c: usize, page: &str| all[c].iter().filter(|t| t.pin.is_none() && t.page.starts_with(page)).count();
        let mut bad = Vec::new();
        if (0..3).all(|c| pins(c) == 0) { bad.push("pin stays removed"); return bad; }
        if (0..3).any(|c| pins(c) != 1) { bad.push("PIN NOT ONCE EVERYWHERE"); }
        if (0..3).any(|c| all[c].iter().any(|t| t.pin.is_some() && t.home != home)) { bad.push("PIN HAS ANOTHER ADDRESS"); }
        let want_x = usize::from(matches!(case, 7 | 8 | 9 | 11));
        if tabs(b, "X") > want_x { bad.push("TWICE"); }
        if tabs(b, "X") < want_x { bad.push("TAB GONE"); }
        if matches!(case, 2 | 8) && tabs(b, "Y") == 0 && !all[b].iter().any(|t| t.page == "Y") { bad.push("OTHER PAGE GONE"); }
        if matches!(case, 2 | 8) && tabs(b, "Y") == 0 && all[b].iter().any(|t| t.page == "Y") { bad.push("PIN SHOWS THE OTHER PAGE"); }
        if back != 3 && [d, e].iter().any(|c| tabs(*c, "X") > 0) { bad.push("TWICE ON ANOTHER COMPUTER"); }
        if (0..3).any(|c| all[c].iter().enumerate().any(|(i, t)| all[c][..i].iter().any(|o| o.key == t.key && o.window == t.window))) { bad.push("TWO TABS ONE KEY"); }
        bad
    };
    let before = judge(&me);
    for c in 0..3 { me.rig.restart(c); }
    me.turns(8, &[2, 1, 0]);
    let (end, after) = (dup_tell(&me, &marks), judge(&me));
    let word = |bad: &[&str]| if bad.is_empty() { "right".to_owned() } else { bad.join(" + ") };
    let verdict = if !did { "NOT REACHED step".to_owned() } else if before == after { word(&after) } else { format!("{} THEN AFTER A RESTART {}", word(&before), word(&after)) };
    let count = |t: &str| t.split(" / ").map(|c| if c == "-" { 0 } else { c.split('+').count() }).collect::<Vec<_>>();
    format!("{verdict} | {label} | START {start} | NOW {now} | AFTER 3 {soon} | AFTER 15 {later} | END {end} | TABS {:?} {:?} {:?} {:?} | OWN ID IS NOT THE KEY {differs} | GAVE {}", count(&now), count(&soon), count(&later), count(&end), given())
}

fn dup_rows(on: bool) {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..5 { for (d, e) in roles() { for r in 0..3 { for a in 0..4 { for c in 0..DUP_CASE.len() { if c != 12 || a == 0 { ways.push((k, d, e, r, a, c)); } } } } } }
    show_rows("dup", ways.par_iter().map(|w| std::panic::catch_unwind(|| dup_row(w.0, w.1, w.2, w.3, w.4, w.5, on)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn dup_table() { dup_rows(false); }

#[test]
fn dup_open_table() { dup_rows(true); }

fn dup_windows_row(kind: usize, d: usize, e: usize, route: usize, back: usize, case: usize, share: bool) -> String {
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} removes, {} brings it back, {} watches | {} | {} | {} | {}", OWN[kind], n[e], n[d], n[b], DUP_ROUTE[route], DUP_BACK[back], DUP_CASE[case], if share { "tabs shared across windows" } else { "each window has its own tabs" });
    let mut me = match dup_start(kind, false) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    if share && !full(&me.rig, b, Action::UpdateSettings { patch: ardia_state::settings::SettingsPatch::new().set("shareTabsAcrossWindows", true), from_sync: false }) { return format!("NOT REACHED sharing | {label}"); }
    while me.rig.windows(b).len() < 2 { open_win(&me.rig.m[b].store, &me.rig.p[b], Some("https://front2.example/")); }
    me.turns(6, &[2, 1, 0]);
    let wins = me.rig.windows(b);
    full(&me.rig, b, Action::FocusWindow { window: wins[0].clone() });
    let pins = |me: &Shared| -> Vec<usize> { let s = me.rig.m[b].store.snapshot(); wins.iter().map(|w| window_pins(&s, w, SPOTS[3])).collect() };
    if pins(&me) != [1, 1] { return format!("NOT REACHED one pin per window {:?} | {label}", pins(&me)); }
    let there = [b, e];
    if route == 0 { me.rig.m[d].engine.stop(false); }
    let Some(on_e) = me.rig.find(e, SPOTS[3]) else { return format!("NOT REACHED pin | {label}") };
    me.page(e, &on_e, true);
    let first = { let s = me.rig.m[b].store.snapshot(); s.windows[&wins[0]].tab_ids.iter().find(|id| s.tabs[*id].pin_home() == SPOTS[3]).cloned() };
    let Some(first) = first else { return format!("NOT REACHED pin in the first window | {label}") };
    let first = make_live(&me.rig.m[b].store, &first);
    dup_remove(&me, e);
    me.turns(4, &there);
    let ord = |me: &Shared, url: &str| -> Vec<Vec<TabId>> { let s = me.rig.m[b].store.snapshot(); wins.iter().map(|w| ordinary(&s, w, url)).collect() };
    let left = ord(&me, SPOTS[3]);
    if left.iter().all(|w| w.is_empty()) || pins(&me) != [0, 0] { return format!("NOT REACHED leftover tab | {label}"); }
    let mut did = true;
    match case {
        1 => { let tabs: Vec<TabId> = left.iter().flatten().cloned().collect(); for w in &wins { let s = me.rig.m[b].store.snapshot(); let other = s.windows[w].tab_ids.iter().find(|id| s.tabs[*id].url.contains("front")).cloned(); if let Some(tab) = other { full(&me.rig, b, Action::ActivateTab { tab }); } } full(&me.rig, b, Action::SleepTabs { tabs }); }
        2 => { let live = make_live(&me.rig.m[b].store, &first); did &= full(&me.rig, b, Action::UpdatePage { tab: live, update: page_to(Y_PAGE) }); }
        3 => did &= full(&me.rig, b, Action::CloseTabs { tabs: left.iter().flatten().cloned().collect(), last_closes_window: false }),
        _ => {}
    }
    me.turns(4, &there);
    let look = |me: &Shared| -> String { let (p, x, y) = (pins(me), ord(me, SPOTS[3]), ord(me, Y_PAGE)); (0..2).map(|w| format!("pin {} X {} Y {}", p[w], x[w].len(), y[w].len())).collect::<Vec<_>>().join(" / ") };
    let (start, had_y) = (look(&me), ord(&me, Y_PAGE).iter().map(Vec::len).collect::<Vec<_>>());
    did &= dup_return(&me, d, e, route, back, false);
    me.turns(14, &[2, 1, 0]);
    let after = look(&me);
    me.turns(10, &[2, 1, 0]);
    let more = look(&me);
    for c in 0..3 { me.rig.restart(c); }
    me.turns(8, &[2, 1, 0]);
    let end = look(&me);
    let (p, x, y) = (pins(&me), ord(&me, SPOTS[3]), ord(&me, Y_PAGE));
    let mut bad = Vec::new();
    if p == [0, 0] { bad.push("pin stays removed"); } else {
        if p != [1, 1] { bad.push("PIN NOT ONCE PER WINDOW"); }
        if x.iter().any(|w| !w.is_empty()) { bad.push("TWICE"); }
        if case == 2 && y.iter().map(Vec::len).collect::<Vec<_>>() != had_y { bad.push("OTHER PAGE CHANGED"); }
        let s = me.rig.m[b].store.snapshot();
        if wins.iter().any(|w| { let keys: Vec<&str> = s.windows[w].tab_ids.iter().filter_map(|id| s.tabs.get(id)).filter(|t| t.profile_id == me.rig.p[b]).map(|t| t.pin_key()).collect(); keys.iter().enumerate().any(|(i, k)| keys[..i].contains(k)) }) { bad.push("TWO TABS ONE KEY"); }
    }
    let verdict = if !did { "NOT REACHED step".to_owned() } else if bad.is_empty() { "right".to_owned() } else { bad.join(" + ") };
    let others: Vec<usize> = [d, e].iter().map(|c| dup_tabs(&me, *c).len()).collect();
    format!("{verdict} | {label} | START {start} | AFTER {after} | 10 MORE {more} | END {end} | ON THE OTHERS {others:?} | GAVE {} | SHAPE {}", given(), shape_word(&me.rig))
}

#[test]
fn dup_windows_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..5 { for (d, e) in roles() { for r in 0..3 { for a in 0..2 { for c in 0..4 { for s in [false, true] { ways.push((k, d, e, r, a, c, s)); } } } } } }
    show_rows("dupwin", ways.par_iter().map(|w| std::panic::catch_unwind(|| dup_windows_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

const HAND_BY: [&str; 2] = ["the watcher removes it by hand", "the remover removes it, so the removal arrives"];
const HAND_BACK: [&str; 4] = ["only the old pin comes back", "the old pin first, then the one pinned by hand", "the one pinned by hand first, then the old pin", "both in the same sync"];

fn dup_hand_row(kind: usize, d: usize, e: usize, route: usize, back: usize, by: usize, order: usize, asleep: bool) -> String {
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} removes, {} brings it back, {} watches | {} | {} | {} | {} | {}", OWN[kind], n[e], n[d], n[b], DUP_ROUTE[route], DUP_BACK[back], HAND_BY[by], HAND_BACK[order], state_word(asleep, "tab"));
    let mut me = match dup_start(kind, false) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let there = [b, e];
    if route == 0 { me.rig.m[d].engine.stop(false); }
    let (Some(on_b), Some(on_e)) = (me.rig.find(b, SPOTS[3]), me.rig.find(e, SPOTS[3])) else { return format!("NOT REACHED pin | {label}") };
    me.page(b, &on_b, true);
    me.page(e, &on_e, true);
    dup_remove(&me, e);
    me.turns(4, &there);
    if !me.rig.m[b].store.snapshot().tabs.contains_key(&on_b) || pins_at(&me.rig, b, SPOTS[3]) != 0 { return format!("NOT REACHED leftover tab | {label}"); }
    let mut marks: Vec<(usize, TabId, &str)> = vec![(b, on_b.clone(), "old")];
    let mut did = full(&me.rig, b, Action::SetPin { tab: on_b.clone(), pin: Some(TabPin::Row) });
    me.turns(4, &there);
    let pinned = dup_tell(&me, &marks);
    let (Some(hand_b), Some(hand_e)) = (me.rig.find(b, SPOTS[3]), me.rig.find(e, SPOTS[3])) else { return format!("NOT REACHED pinned by hand on both | {label} | {pinned}") };
    if hand_b != on_b { marks.push((b, hand_b.clone(), "new")); }
    me.page(b, &hand_b, true);
    me.page(e, &hand_e, true);
    if by == 0 { dup_remove(&me, b); if order == 0 { me.turns(4, &there); } else { me.cyc(b, 3); } } else { dup_remove(&me, e); me.turns(4, &there); }
    if pins_at(&me.rig, b, SPOTS[3]) != 0 { return format!("NOT REACHED removed again | {label} | {}", dup_tell(&me, &marks)); }
    if asleep { me.page(b, &on_b, false); }
    let start = dup_tell(&me, &marks);
    let again = |me: &Shared| if by == 0 { into(&me.rig, e, 3, &["Case", "Team"]) } else { full(&me.rig, e, Action::SetPin { tab: hand_e.clone(), pin: Some(TabPin::Row) }) };
    match order {
        0 => { did &= dup_return(&me, d, e, route, back, false); me.cyc(d, 2); me.turns(1, &there); }
        1 => { did &= dup_return(&me, d, e, route, back, false); me.cyc(d, 2); me.cyc(b, 2); did &= again(&me); me.cyc(e, 2); me.cyc(b, 1); }
        2 => { did &= again(&me); me.cyc(e, 2); me.cyc(b, 2); did &= dup_return(&me, d, e, route, back, false); me.cyc(d, 2); me.cyc(b, 1); }
        _ => { did &= again(&me); me.cyc(e, 2); did &= dup_return(&me, d, e, route, back, false); me.cyc(d, 2); me.cyc(b, 1); }
    }
    let now = dup_tell(&me, &marks);
    me.turns(3, &[2, 1, 0]);
    let soon = dup_tell(&me, &marks);
    let mut looks = std::collections::BTreeSet::new();
    let keys = |me: &Shared| (0..3).map(|c| dup_tabs(me, c).iter().map(|t| format!("{}={}={}", t.id, t.key, t.pin.is_some())).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("/");
    for _ in 0..12 { me.turns(1, &[2, 1, 0]); looks.insert(keys(&me)); }
    let later = dup_tell(&me, &marks);
    let files = |me: &Shared| -> std::collections::BTreeSet<_> { super::tests::folder_files(me.rig.folder.path()).into_iter().collect() };
    let known = files(&me);
    me.turns(4, &[2, 1, 0]);
    let calm = files(&me) == known;
    for c in 0..3 { me.rig.restart(c); }
    me.turns(8, &[2, 1, 0]);
    let end = dup_tell(&me, &marks);
    let all: Vec<Vec<DupTab>> = (0..3).map(|c| dup_tabs(&me, c)).collect();
    let pins: Vec<usize> = all.iter().map(|c| c.iter().filter(|t| t.pin.is_some()).count()).collect();
    let tabs: Vec<usize> = all.iter().map(|c| c.iter().filter(|t| t.pin.is_none()).count()).collect();
    let mut bad: Vec<&str> = Vec::new();
    if all.iter().any(|c| c.is_empty()) { bad.push("PAGE GONE"); }
    if pins == [0, 0, 0] { bad.push("pin stays removed"); } else {
        if pins[0] != pins[1] || pins[1] != pins[2] { bad.push("PINS DIFFER"); }
        if pins.iter().any(|n| *n > 1) { bad.push("two pins"); }
        if tabs[b] > 0 { bad.push("TWICE"); }
        if tabs[d] + tabs[e] > 0 { bad.push("TWICE ON ANOTHER COMPUTER"); }
    }
    if all.iter().any(|c| c.iter().enumerate().any(|(i, t)| c[..i].iter().any(|o| o.key == t.key && o.window == t.window))) { bad.push("TWO TABS ONE KEY"); }
    if looks.len() > 1 { bad.push("KEEPS CHANGING"); }
    if !calm { bad.push("NOT AT REST"); }
    let verdict = if !did { "NOT REACHED step".to_owned() } else if bad.is_empty() { "right".to_owned() } else { bad.join(" + ") };
    format!("{verdict} | {label} | PINNED {pinned} | START {start} | NOW {now} | AFTER 3 {soon} | AFTER 15 {later} | END {end} | PINS {pins:?} TABS {tabs:?} | GAVE {}", given())
}

#[test]
fn dup_hand_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..5 { for (d, e) in roles() { for r in 0..3 { for a in 0..3 { for y in 0..2 { for o in 0..4 { for s in [false, true] { if o == 0 || (a == 0 && !s) { ways.push((k, d, e, r, a, y, o, s)); } } } } } } } }
    show_rows("duphand", ways.par_iter().map(|w| std::panic::catch_unwind(|| dup_hand_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

fn dup_both_once(kind: usize, d: usize, e: usize, route: usize, back: usize, front: usize) -> (String, String) {
    let b = 3 - d - e;
    let mut me = match dup_start(kind, false) { Ok(me) => me, Err(e) => return (e, String::new()) };
    while me.rig.windows(b).len() < 2 { open_win(&me.rig.m[b].store, &me.rig.p[b], Some("https://front2.example/")); }
    me.turns(6, &[2, 1, 0]);
    let wins = me.rig.windows(b);
    full(&me.rig, b, Action::FocusWindow { window: wins[front].clone() });
    let own: Vec<Option<TabId>> = { let s = me.rig.m[b].store.snapshot(); wins.iter().map(|w| s.windows[w].tab_ids.iter().find(|id| s.tabs[*id].pin_home() == SPOTS[3]).cloned()).collect() };
    let [Some(one), Some(two)] = &own[..] else { return ("NOT REACHED a pin in both windows".into(), String::new()) };
    if route == 0 { me.rig.m[d].engine.stop(false); }
    let Some(on_e) = me.rig.find(e, SPOTS[3]) else { return ("NOT REACHED pin".into(), String::new()) };
    me.page(e, &on_e, true);
    me.page(b, one, true);
    me.page(b, two, true);
    dup_remove(&me, e);
    me.turns(4, &[b, e]);
    let ord = |me: &Shared| -> Vec<usize> { let s = me.rig.m[b].store.snapshot(); wins.iter().map(|w| ordinary(&s, w, SPOTS[3]).len()).collect() };
    let left = ord(&me);
    if left != [1, 1] { return (format!("NOT REACHED open in both windows {left:?}"), String::new()); }
    let did = dup_return(&me, d, e, route, back, false);
    me.turns(14, &[2, 1, 0]);
    for c in 0..3 { me.rig.restart(c); }
    me.turns(8, &[2, 1, 0]);
    let s = me.rig.m[b].store.snapshot();
    let members = crate::adapters::pinned::pinned_members(&s);
    let state = |id: &TabId| s.tabs.get(id).map_or("gone", |t| if t.pin.is_some() || members.contains(id) { "is the pin" } else { "stays a tab" });
    let pins: Vec<usize> = wins.iter().map(|w| window_pins(&s, w, SPOTS[3])).collect();
    (if did { "done".into() } else { "NOT REACHED step".into() }, format!("front window's {}, other window's {}, pins {pins:?}, tabs {:?}", state(if front == 0 { one } else { two }), state(if front == 0 { two } else { one }), ord(&me)))
}

#[test]
fn dup_both_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in 0..5 { for (d, e) in roles() { for r in 0..3 { for a in 0..2 { for f in 0..2 { ways.push((k, d, e, r, a, f)); } } } } }
    show_rows("dupboth", ways.par_iter().map(|w| {
        let runs: Vec<(String, String)> = (0..5).map(|_| std::panic::catch_unwind(|| dup_both_once(w.0, w.1, w.2, w.3, w.4, w.5)).unwrap_or_else(|_| ("PANIC".into(), String::new()))).collect();
        let kinds: std::collections::BTreeSet<&(String, String)> = runs.iter().collect();
        let n = ["A", "B", "C"];
        format!("{} | {} | {} removes, {} brings it back, {} watches | {} | {} | {} | {}", if kinds.len() > 1 { "CHANGES FROM RUN TO RUN" } else { "the same every time" }, OWN[w.0], n[w.2], n[w.1], n[3 - w.1 - w.2], DUP_ROUTE[w.3], DUP_BACK[w.4], ["first window in front", "second window in front"][w.5], kinds.iter().map(|k| format!("{} {}", k.0, k.1)).collect::<Vec<_>>().join(" || "))
    }).collect());
}

const SPLIT: [(usize, usize); 3] = [(2, 1), (3, 1), (3, 2)];
const FRONT: [&str; 4] = ["its window in front", "another window in front", "its window in front, then another one", "another window in front, then its window"];
const ALSO: [&str; 5] = ["no other change", "a folder renamed too", "a folder moved too", "another pin moved too", "another pin removed too"];
const OTHER_PIN: &str = "https://p2.example/";

fn second_start(kind: usize, b: usize, many: usize, share: bool) -> Result<(Shared, Vec<WindowId>), String> {
    let me = dup_start(kind, false)?;
    if !me.rig.pin(0, OTHER_PIN, "row") { return Err("NOT REACHED the other pin".into()); }
    if share && !full(&me.rig, b, Action::UpdateSettings { patch: ardia_state::settings::SettingsPatch::new().set("shareTabsAcrossWindows", true), from_sync: false }) { return Err("NOT REACHED sharing".into()); }
    while me.rig.windows(b).len() < many { open_win(&me.rig.m[b].store, &me.rig.p[b], Some(&format!("https://front{}.example/", me.rig.windows(b).len()))); }
    me.turns(6, &[2, 1, 0]);
    let wins = me.rig.windows(b);
    let s = me.rig.m[b].store.snapshot();
    if wins.len() != many || wins.iter().any(|w| window_pins(&s, w, SPOTS[3]) != 1 || window_pins(&s, w, OTHER_PIN) != 1) || (0..3).any(|c| pins_at(&me.rig, c, OTHER_PIN) != 1) { return Err("NOT REACHED both pins in every window".into()); }
    Ok((me, wins))
}

fn pin_in_window(me: &Shared, b: usize, window: &WindowId, url: &str) -> Option<TabId> {
    let s = me.rig.m[b].store.snapshot();
    s.windows[window].tab_ids.iter().find(|id| s.tabs[*id].pin_home() == url).cloned()
}

fn focus(me: &Shared, b: usize, window: &WindowId) -> bool { full(&me.rig, b, Action::FocusWindow { window: window.clone() }) }

fn second_change(me: &Shared, d: usize, also: usize) -> bool {
    let named = |names: &[&str]| group_named(&me.rig, d, names);
    match also {
        1 => named(&["Case", "Team"]).is_some_and(|group| full(&me.rig, d, Action::UpdateGroup { group, patch: ardia_state::actions::GroupPatch { name: Some("Renamed".into()), ..Default::default() } })),
        2 => named(&["Case", "Team"]).zip(named(&["Shelf"])).is_some_and(|(outer, group)| full(&me.rig, d, Action::MoveGroup { group, before: None, pinned: true, parent: Some(outer) })),
        3 => me.rig.find(d, OTHER_PIN).zip(named(&["Shelf"])).is_some_and(|(tab, group)| full(&me.rig, d, Action::DropIntoGroup { group, tabs: vec![tab] })),
        4 => me.rig.find(d, OTHER_PIN).is_some_and(|tab| full(&me.rig, d, Action::SetPin { tab, pin: None })),
        _ => true,
    }
}

fn window_look(me: &Shared, b: usize, wins: &[WindowId]) -> String {
    let s = me.rig.m[b].store.snapshot();
    wins.iter().map(|w| format!("pin {} X {}", window_pins(&s, w, SPOTS[3]), ordinary(&s, w, SPOTS[3]).len())).collect::<Vec<_>>().join(" / ")
}

fn second_row(kind: usize, d: usize, e: usize, off: bool, split: usize, share: bool, back: usize, also: usize, front: usize) -> String {
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let (many, at) = SPLIT[split];
    let label = format!("{} | {} removes, {} brings it back, {} watches | {} | open in window {} of {many} | {} | {} | {} | {}", OWN[kind], n[e], n[d], n[b], if off { "sync off and on" } else { "only offline" }, at + 1, if share { "tabs shared across windows" } else { "each window has its own tabs" }, DUP_BACK[back], ALSO[also], FRONT[front]);
    let (mut me, wins) = match second_start(kind, b, many, share) { Ok(x) => x, Err(e) => return format!("{e} | {label}") };
    let another = &wins[0];
    let there = [b, e];
    if off { me.rig.m[d].engine.stop(false); }
    let (Some(on_b), Some(on_e)) = (pin_in_window(&me, b, &wins[at], SPOTS[3]), me.rig.find(e, SPOTS[3])) else { return format!("NOT REACHED pin | {label}") };
    me.page(e, &on_e, true);
    for (w, window) in wins.iter().enumerate() {
        let s = me.rig.m[b].store.snapshot();
        let rest = s.windows[window].tab_ids.iter().find(|id| s.tabs[*id].url.contains("front") || s.tabs[*id].url.contains("filler")).cloned();
        if let Some(tab) = rest { full(&me.rig, b, Action::ActivateTab { tab }); }
        if w != at { if let Some(copy) = pin_in_window(&me, b, window, SPOTS[3]) { me.page(b, &copy, false); } }
    }
    let on_b = make_live(&me.rig.m[b].store, &on_b);
    focus(&me, b, if front == 0 || front == 2 { &wins[at] } else { another });
    dup_remove(&me, e);
    me.turns(4, &there);
    let left: Vec<usize> = { let s = me.rig.m[b].store.snapshot(); wins.iter().map(|w| ordinary(&s, w, SPOTS[3]).len()).collect() };
    let want: Vec<usize> = (0..many).map(|w| usize::from(share || w == at)).collect();
    if left != want || me.rig.m[b].store.snapshot().tabs.get(&on_b).is_none_or(|t| t.window_id != wins[at]) { return format!("NOT REACHED only open there {left:?} | {label}"); }
    if front == 2 { focus(&me, b, another); }
    if front == 3 { focus(&me, b, &wins[at]); }
    let start = window_look(&me, b, &wins);
    let Some(tab) = me.rig.find(d, SPOTS[3]) else { return format!("NOT REACHED pin on the returner | {label}") };
    let want_tab = tab.clone();
    let mut did = match back { 1 => full(&me.rig, d, Action::SetPin { tab, pin: Some(TabPin::TILE) }), 2 => into(&me.rig, d, 3, &["Shelf"]) && loosened(&me.rig, d, 3), _ => into(&me.rig, d, 3, &["Shelf"]) };
    did &= second_change(&me, d, also);
    want_from(&me.rig, d, &want_tab);
    if off { let _ = me.rig.m[d].engine.enter_phrase(&pstr(me.rig.folder.path()), &me.rig.m[e].words()); }
    me.cyc(d, 2);
    me.cyc(b, 1);
    let now = window_look(&me, b, &wins);
    me.turns(4, &[2, 1, 0]);
    let soon = window_look(&me, b, &wins);
    me.turns(11, &[2, 1, 0]);
    let later = window_look(&me, b, &wins);
    for c in 0..3 { me.rig.restart(c); }
    me.turns(8, &[2, 1, 0]);
    let end = window_look(&me, b, &wins);
    let pins = |url: &str| -> Vec<usize> { (0..3).map(|c| pins_at(&me.rig, c, url)).collect() };
    let (x, other, inside) = (pins(SPOTS[3]), pins(OTHER_PIN), [pins(SPOTS[1]), pins(SPOTS[4]), pins(SPOTS[5])]);
    let s = me.rig.m[b].store.snapshot();
    let mut bad = Vec::new();
    if x == [0, 0, 0] { bad.push("X PIN GONE EVERYWHERE"); } else if x != [1, 1, 1] || wins.iter().any(|w| window_pins(&s, w, SPOTS[3]) != 1) { bad.push("X PIN NOT ONCE PER WINDOW"); }
    if also != 4 && other == [0, 0, 0] { bad.push("OTHER PIN GONE EVERYWHERE"); } else if also != 4 && (other != [1, 1, 1] || wins.iter().any(|w| window_pins(&s, w, OTHER_PIN) != 1)) { bad.push("OTHER PIN NOT ONCE PER WINDOW"); }
    if also == 4 && other != [0, 0, 0] { bad.push("OTHER PIN NOT REMOVED"); }
    if inside[0] != [1, 1, 1] || (0..3).any(|c| inside[1][c] + inside[2][c] != 1) { bad.push("A PIN IN A FOLDER GONE"); }
    let tabs: Vec<usize> = wins.iter().map(|w| ordinary(&s, w, SPOTS[3]).len()).collect();
    if tabs.iter().any(|n| *n > 0) && x != [0, 0, 0] { bad.push("TWICE"); }
    if x[b] == 0 && tabs.iter().all(|n| *n == 0) { bad.push("PAGE GONE ON B"); }
    if soon != later { bad.push("KEEPS CHANGING"); }
    let verdict = if !did { "NOT REACHED step".to_owned() } else if bad.is_empty() { "right".to_owned() } else { bad.join(" + ") };
    format!("{verdict} | {label} | START {start} | NOW {now} | AFTER 4 {soon} | AFTER 15 {later} | END {end} | X {x:?} OTHER {other:?} IN FOLDERS {inside:?} | GAVE {} | SHAPE {}", given(), shape_word(&me.rig))
}

fn second_rows(share: bool) {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in roles() { for off in [false, true] { for w in 0..3 { for a in 0..3 { for c in 0..5 { for f in 0..4 { ways.push((k, d, e, off, w, a, c, f)); } } } } } } }
    show_rows("second", ways.par_iter().map(|w| std::panic::catch_unwind(|| second_row(w.0, w.1, w.2, w.3, w.4, share, w.5, w.6, w.7)).unwrap_or_else(|_| format!("PANIC | {w:?} {share}"))).collect());
}

#[test]
fn second_own_table() { second_rows(false); }

#[test]
fn second_shared_table() { second_rows(true); }

const ARRIVES: [&str; 5] = ["a folder is renamed", "another pin is moved", "X itself is renamed", "X itself is moved into Shelf", "nothing arrives"];

fn unsent_row(kind: usize, a: usize, b: usize, split: usize, share: bool, front: bool, what: usize, first: bool, away: bool) -> String {
    let c = 3 - a - b;
    let n = ["A", "B", "C"];
    let (many, at) = SPLIT[split];
    let label = format!("{} | {} unpins, {} changes, {} watches | window {} of {many} | {} | {} | {} | {}", OWN[kind], n[b], n[a], n[c], at + 1, if share { "tabs shared across windows" } else { "each window has its own tabs" }, if front { "its window in front" } else { "another window in front" }, ARRIVES[what], if first { "changed before the unpinning" } else { "changed after the unpinning" }.to_owned() + if away { ", unpinned while sync is off" } else { "" });
    let (mut me, wins) = match second_start(kind, b, many, share) { Ok(x) => x, Err(e) => return format!("{e} | {label}") };
    focus(&me, b, if front { &wins[at] } else { &wins[0] });
    let Some(on_b) = pin_in_window(&me, b, &wins[at], SPOTS[3]) else { return format!("NOT REACHED pin | {label}") };
    let on_b = make_live(&me.rig.m[b].store, &on_b);
    let change = |me: &Shared| match what {
        0 => second_change(me, a, 1),
        1 => second_change(me, a, 3),
        2 => me.rig.find(a, SPOTS[3]).is_some_and(|tab| full(&me.rig, a, Action::RenameTab { tab, title: Some("Named".into()) })),
        3 => into(&me.rig, a, 3, &["Shelf"]),
        _ => true,
    };
    let mut did = true;
    if away { me.rig.m[b].engine.stop(false); }
    if first { did &= change(&me); me.cyc(a, 2); }
    did &= full(&me.rig, b, Action::SetPin { tab: on_b.clone(), pin: None });
    if !front { focus(&me, b, &wins[0]); }
    if !first { did &= change(&me); me.cyc(a, 2); }
    let start = window_look(&me, b, &wins);
    if pins_at(&me.rig, b, SPOTS[3]) != 0 { return format!("NOT REACHED unpinned on B {start} | {label}"); }
    if away { let _ = me.rig.m[b].engine.enter_phrase(&pstr(me.rig.folder.path()), &me.rig.m[a].words()); }
    me.cyc(b, 1);
    let now = window_look(&me, b, &wins);
    me.turns(4, &[2, 1, 0]);
    let soon = window_look(&me, b, &wins);
    me.turns(11, &[2, 1, 0]);
    let later = window_look(&me, b, &wins);
    let pins: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, SPOTS[3])).collect();
    let tabs = |me: &Shared| -> Vec<TabId> { let s = me.rig.m[b].store.snapshot(); wins.iter().flat_map(|w| ordinary(&s, w, SPOTS[3])).collect() };
    let have = tabs(&me);
    let same = have.contains(&on_b);
    let shut = have.first().is_some_and(|tab| full(&me.rig, b, Action::CloseTabs { tabs: vec![tab.clone()], last_closes_window: false }));
    me.turns(3, &[2, 1, 0]);
    let closed = tabs(&me).len();
    let reopened = full(&me.rig, b, Action::ReopenClosed { window: Some(wins[at].clone()) });
    me.turns(3, &[2, 1, 0]);
    let open = tabs(&me).len();
    let pins_after: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, SPOTS[3])).collect();
    for c in 0..3 { me.rig.restart(c); }
    me.turns(8, &[2, 1, 0]);
    let end = window_look(&me, b, &wins);
    let mut bad: Vec<String> = Vec::new();
    if pins == [0, 0, 0] { bad.push("removed everywhere".into()); } else if pins == [1, 1, 1] { bad.push("pin is there everywhere".into()); } else { bad.push("PINS DIFFER".into()); }
    if have.is_empty() { bad.push("NO TAB LEFT ON B".into()); }
    if soon != later { bad.push("KEEPS CHANGING".into()); }
    if !did { bad.insert(0, "NOT REACHED step".into()); }
    format!("{} | {label} | START {start} | NOW {now} | AFTER 4 {soon} | AFTER 15 {later} | END {end} | PINS {pins:?} | X TABS {} same tab {same} | closed {shut} leaves {closed} | reopened {reopened} makes {open} | PINS AFTER {pins_after:?}", bad.join(" + "), have.len())
}

fn unsent_rows(away: bool) {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (a, b) in roles() { for w in 0..3 { for s in [false, true] { for f in [false, true] { for c in 0..5 { for o in [false, true] { ways.push((k, a, b, w, s, f, c, o)); } } } } } } }
    show_rows("unsent", ways.par_iter().map(|w| std::panic::catch_unwind(|| unsent_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7, away)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn unsent_table() { unsent_rows(false); }

#[test]
fn unsent_away_table() { unsent_rows(true); }

const OPEN_IN: [(usize, &[usize]); 4] = [(2, &[1]), (3, &[1]), (3, &[2]), (3, &[1, 2])];
const RETURNS_AS: [&str; 16] = ["into Shelf beside another page", "into a new folder, alone", "into a new folder with a new page", "into a new folder inside Case, alone", "into Shelf, whose other page leaves", "as a Top App", "as a loose row", "into Shelf, ungrouped elsewhere before", "into Shelf, ungrouped elsewhere after", "into Shelf, emptied elsewhere before", "into Shelf, emptied elsewhere after", "into a new folder inside Shelf, ungrouped elsewhere before", "into a new folder inside Shelf, ungrouped elsewhere after", "into a new folder inside Shelf, emptied elsewhere before", "into a new folder inside Shelf, emptied elsewhere after", "into Case"];

fn folder_removed(me: &Shared, e: usize, how: usize) -> bool {
    if (how - 7) % 4 < 2 { group_named(&me.rig, e, &["Shelf"]).is_some_and(|group| full(&me.rig, e, Action::Ungroup { group })) } else { me.rig.unpin(e, SPOTS[1]) }
}
const BESIDES: [&str; 5] = ["no other change", "Case is renamed", "another pin moves into Case", "another pin is removed", "a new pin is added"];
const TAB_STATE: [&str; 9] = ["loaded", "the active tab there", "asleep", "alone in an ordinary group", "in an ordinary group with another tab", "on another page", "went to another page and came back", "its folder was turned into a group elsewhere", "its folder was turned into a group right there"];
const ADDED: &str = "https://added.example/";
const MATE: &str = "https://mate.example/";

fn new_folder(me: &Shared, d: usize, tab: &TabId) -> bool { full(&me.rig, d, Action::GroupTabs { tabs: vec![tab.clone()], name: "Fresh".into(), pinned: true }) }

fn returned_as(me: &Shared, d: usize, how: usize) -> bool {
    let Some(tab) = me.rig.find(d, SPOTS[3]) else { return false };
    let case = || group_named(&me.rig, d, &["Case", "Team"]);
    let fresh = || group_named(&me.rig, d, &["Fresh"]);
    if [0, 5, 6].contains(&how) && me.rig.m[d].store.snapshot().group_of(tab.as_str()).is_some() && !loosened(&me.rig, d, 3) { return false; }
    match how {
        0 => into(&me.rig, d, 3, &["Shelf"]),
        1 => new_folder(me, d, &tab),
        2 => {
            let Some(window) = me.rig.windows(d).first().cloned() else { return false };
            if !new_folder(me, d, &tab) || !full(&me.rig, d, Action::NewTab { window, tab: NewTab { url: Some(MATE.into()), background: true, ..NewTab::default() } }) { return false; }
            let s = me.rig.m[d].store.snapshot();
            let mate = s.tabs.values().find(|t| t.url == MATE).map(|t| t.id.clone());
            mate.zip(fresh()).is_some_and(|(mate, group)| full(&me.rig, d, Action::DropIntoGroup { group, tabs: vec![mate] }))
        }
        3 => new_folder(me, d, &tab) && fresh().zip(case()).is_some_and(|(group, outer)| full(&me.rig, d, Action::MoveGroup { group, before: None, pinned: true, parent: Some(outer) })),
        4 => into(&me.rig, d, 3, &["Shelf"]) && loosened(&me.rig, d, 1),
        5 => full(&me.rig, d, Action::SetPin { tab, pin: Some(TabPin::TILE) }),
        15 => into(&me.rig, d, 3, &["Case", "Team"]),
        7..=10 => into(&me.rig, d, 3, &["Shelf"]),
        11..=14 => new_folder(me, d, &tab) && fresh().zip(group_named(&me.rig, d, &["Shelf"])).is_some_and(|(group, outer)| full(&me.rig, d, Action::MoveGroup { group, before: None, pinned: true, parent: Some(outer) })),
        _ => into(&me.rig, d, 3, &["Shelf"]) && loosened(&me.rig, d, 3),
    }
}

fn besides(me: &Shared, d: usize, what: usize) -> bool {
    let case = || group_named(&me.rig, d, &["Case", "Team"]);
    match what {
        1 => case().is_some_and(|group| full(&me.rig, d, Action::UpdateGroup { group, patch: ardia_state::actions::GroupPatch { name: Some("Renamed".into()), ..Default::default() } })),
        2 => me.rig.find(d, OTHER_PIN).zip(case()).is_some_and(|(tab, group)| full(&me.rig, d, Action::DropIntoGroup { group, tabs: vec![tab] })),
        3 => me.rig.find(d, OTHER_PIN).is_some_and(|tab| full(&me.rig, d, Action::SetPin { tab, pin: None })),
        4 => me.rig.pin(d, ADDED, "row"),
        _ => true,
    }
}

fn reaches_others(state: &ardia_state::BrowserState, wins: &[WindowId], from: usize) -> String {
    let find = |s: &ardia_state::BrowserState, w: &WindowId| { let members = crate::adapters::pinned::pinned_members(s); s.windows[w].tab_ids.iter().find(|id| s.tabs[*id].pin_home() == SPOTS[3] && (s.tabs[*id].pin.is_some() || members.contains(*id))).cloned() };
    let Some(tab) = find(state, &wins[from]) else { return "no pin there".into() };
    let member = state.tabs[&tab].pin.is_none();
    let run = |acts: Vec<Action>| -> (bool, ardia_state::BrowserStore) { let store = ardia_state::BrowserStore::in_memory(state.clone(), fresh_ids()); let ok = acts.into_iter().all(|a| store.dispatch(a).is_ok()); (ok, store) };
    let mut unpin = Vec::new();
    let depth = std::iter::successors(state.group_of(tab.as_str()).map(|g| g.id.clone()), |g| state.groups.get(g).and_then(|g| g.parent_id.clone())).count();
    if member { for _ in 0..depth { unpin.push(Action::RemoveFromGroups { tabs: vec![tab.clone()] }); } }
    unpin.push(Action::SetPin { tab: tab.clone(), pin: None });
    let (ok, store) = run(unpin);
    let s = store.snapshot();
    let unpinned: Vec<usize> = wins.iter().map(|w| window_pins(&s, w, SPOTS[3])).collect();
    let case = state.groups.values().find(|g| g.pinned && g.window_id == wins[from] && ["Case", "Team", "Renamed"].contains(&g.name.as_str())).map(|g| g.id.clone());
    let moved = case.map(|group| { let (ok, store) = run(vec![Action::DropIntoGroup { group, tabs: vec![tab.clone()] }]); let s = store.snapshot(); let at: Vec<String> = wins.iter().map(|w| find(&s, w).and_then(|t| s.group_of(t.as_str()).map(|g| g.name.clone())).unwrap_or_else(|| "-".into())).collect(); format!("{ok} {}", at.join(",")) }).unwrap_or_else(|| "no Case".into());
    let (shut, store) = run(vec![Action::CloseTabs { tabs: vec![tab.clone()], last_closes_window: false }]);
    let s = store.snapshot();
    let closed: Vec<usize> = wins.iter().map(|w| window_pins(&s, w, SPOTS[3])).collect();
    let (named, store) = run(vec![Action::RenameTab { tab: tab.clone(), title: Some("Renamed here".into()) }]);
    let s = store.snapshot();
    let names = wins.iter().filter(|w| find(&s, w).is_some_and(|t| s.tabs[&t].custom_title.as_deref() == Some("Renamed here"))).count();
    format!("unpin {ok} {unpinned:?}, move {moved}, close {shut} {closed:?}, rename {named} {names} of {}", wins.len())
}

type FolderWay = (usize, bool, usize, usize, bool, usize, usize, usize, usize, bool);

fn folder_row(way: FolderWay) -> String {
    let (kind, handed, d, e, off, split, how, what, state, share) = way;
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let (many, at) = OPEN_IN[split];
    let label = format!("{} | {} removes, {} brings it back, {} watches | {} | open in {} of {many} windows ({}) | {} | {} | {} | {} | {}", OWN[kind], n[e], n[d], n[b], if off { "sync off and on" } else { "only offline" }, at.len(), at.iter().map(|w| (w + 1).to_string()).collect::<Vec<_>>().join(" and "), if handed { "handed over from the front window" } else { "loaded only there" }, RETURNS_AS[how], BESIDES[what], TAB_STATE[state], if share { "tabs shared across windows" } else { "each window has its own tabs" });
    let (mut me, wins) = match second_start(kind, b, many, share) { Ok(x) => x, Err(e) => return format!("{e} | {label}") };
    let former = state >= 7;
    if former {
        if !into(&me.rig, 0, 3, &["Shelf"]) { return format!("NOT REACHED X in Shelf first | {label}"); }
        me.turns(6, &[2, 1, 0]);
        let s = me.rig.m[b].store.snapshot();
        if wins.iter().any(|w| window_pins(&s, w, SPOTS[3]) != 1) || (0..3).any(|c| me.rig.find(c, SPOTS[3]).is_none_or(|t| me.rig.m[c].store.snapshot().group_of(t.as_str()).is_none_or(|g| g.name != "Shelf"))) { return format!("NOT REACHED X in Shelf everywhere | {label}"); }
        for (w, window) in wins.iter().enumerate() { if let Some(copy) = pin_in_window(&me, b, window, SPOTS[1]) { me.page(b, &copy, at.contains(&w)); } }
    }
    let there = [b, e];
    focus(&me, b, &wins[0]);
    let Some(on_e) = me.rig.find(e, SPOTS[3]) else { return format!("NOT REACHED pin | {label}") };
    me.page(e, &on_e, true);
    for (w, window) in wins.iter().enumerate() {
        let s = me.rig.m[b].store.snapshot();
        let rest = s.windows[window].tab_ids.iter().find(|id| s.tabs[*id].url.contains("front") || s.tabs[*id].url.contains("filler")).cloned();
        if let Some(tab) = rest { full(&me.rig, b, Action::ActivateTab { tab }); }
        if let Some(copy) = pin_in_window(&me, b, window, SPOTS[3]) { me.page(b, &copy, handed && w == 0); }
    }
    let mut mine: Vec<TabId> = Vec::new();
    for (i, w) in at.iter().enumerate() {
        let Some(copy) = pin_in_window(&me, b, &wins[*w], SPOTS[3]) else { return format!("NOT REACHED copy | {label}") };
        if handed && i == 0 { mine.push(make_live(&me.rig.m[b].store, &copy)); } else { me.page(b, &copy, true); mine.push(copy); }
    }
    let own_key = { let s = me.rig.m[b].store.snapshot(); mine.iter().map(|t| s.tabs[t].pin_key() == t.as_str()).collect::<Vec<_>>() };
    if off { me.rig.m[d].engine.stop(false); }
    focus(&me, b, &wins[0]);
    if former {
        let c = if state == 7 { e } else { b };
        let s = me.rig.m[c].store.snapshot();
        let group = s.groups.values().find(|g| g.pinned && g.name == "Shelf" && (c == e || g.window_id == wins[at[0]])).map(|g| g.id.clone());
        if !group.is_some_and(|group| full(&me.rig, c, Action::MoveGroup { group, before: None, pinned: false, parent: None })) { return format!("NOT REACHED turning the folder into a group | {label}"); }
    } else { dup_remove(&me, e); }
    me.turns(4, &there);
    let left: Vec<usize> = { let s = me.rig.m[b].store.snapshot(); wins.iter().map(|w| ordinary(&s, w, SPOTS[3]).len()).collect() };
    let want: Vec<usize> = (0..many).map(|w| usize::from(share || at.contains(&w))).collect();
    if (state != 8 && left != want) || (state == 8 && left[at[0]] != 1) || pins_at(&me.rig, b, SPOTS[3]) != 0 || mine.iter().any(|t| !me.rig.m[b].store.snapshot().tabs.contains_key(t)) { return format!("NOT REACHED only open there {left:?} | {label}"); }
    let mut did = true;
    for (tab, w) in mine.iter().zip(at) {
        match state {
            1 => did &= full(&me.rig, b, Action::ActivateTab { tab: tab.clone() }),
            2 => me.page(b, tab, false),
            3 => did &= full(&me.rig, b, Action::GroupTabs { tabs: vec![tab.clone()], name: "Errands".into(), pinned: false }),
            4 => {
                let mate = me.rig.m[b].store.dispatch(Action::NewTab { window: wins[*w].clone(), tab: NewTab { url: Some("https://errand.example/".into()), background: true, ..NewTab::default() } }).ok().and_then(|o| o.tab);
                did &= mate.is_some_and(|mate| full(&me.rig, b, Action::GroupTabs { tabs: vec![tab.clone(), mate], name: "Errands".into(), pinned: false }));
            }
            5 => did &= me.go(b, tab, Y_PAGE, false),
            6 => { did &= me.go(b, tab, Y_PAGE, false); did &= me.go(b, tab, SPOTS[3], false); }
            _ => {}
        }
    }
    focus(&me, b, &wins[0]);
    me.turns(3, &there);
    let former_group = |me: &Shared| -> String { let s = me.rig.m[b].store.snapshot(); let all: Vec<String> = s.groups.values().filter(|g| g.name == "Shelf" && wins.contains(&g.window_id)).map(|g| { let pages: Vec<&str> = g.tab_ids.iter().filter_map(|t| s.tabs.get(t)).map(|t| if t.pin_home() == SPOTS[3] || t.url == SPOTS[3] { "X" } else { "other" }).collect(); format!("{} in window {}: {}", if g.pinned { "folder" } else { "group" }, wins.iter().position(|w| *w == g.window_id).unwrap() + 1, pages.join(",")) }).collect(); if all.is_empty() { "none".into() } else { all.join("; ") } };
    let group_was = if former { former_group(&me) } else { String::new() };
    let start = window_look(&me, b, &wins);
    let actives = |me: &Shared| -> Vec<Option<TabId>> { let s = me.rig.m[b].store.snapshot(); wins.iter().map(|w| s.windows[w].active_tab().cloned()).collect() };
    let loose = |me: &Shared| -> std::collections::BTreeSet<String> { let s = me.rig.m[b].store.snapshot(); let members = crate::adapters::pinned::pinned_members(&s); s.tabs.values().filter(|t| t.pin.is_none() && !members.contains(&t.id) && t.pin_home() != SPOTS[3] && t.url != SPOTS[3]).map(|t| t.id.to_string()).collect() };
    let (active_was, loose_was) = (actives(&me), loose(&me));
    if (7..15).contains(&how) && how % 2 == 1 { did &= folder_removed(&me, e, how); me.turns(4, &there); }
    did &= returned_as(&me, d, how);
    did &= besides(&me, d, what);
    if let Some(tab) = me.rig.find(d, SPOTS[3]) { want_from(&me.rig, d, &tab); }
    if (7..15).contains(&how) && how % 2 == 0 { did &= folder_removed(&me, e, how); me.turns(4, &there); }
    if off { let _ = me.rig.m[d].engine.enter_phrase(&pstr(me.rig.folder.path()), &me.rig.m[e].words()); }
    me.cyc(d, 2);
    me.cyc(b, 1);
    let now = window_look(&me, b, &wins);
    me.turns(4, &[2, 1, 0]);
    let soon = window_look(&me, b, &wins);
    me.turns(11, &[2, 1, 0]);
    let later = window_look(&me, b, &wins);
    let (active_same, lost_tabs) = (actives(&me) == active_was, loose_was.iter().filter(|t| !me.rig.m[b].store.snapshot().tabs.contains_key(t.as_str())).count());
    let group_is = if former { former_group(&me) } else { String::new() };
    let s = me.rig.m[b].store.snapshot();
    let members = crate::adapters::pinned::pinned_members(&s);
    let fate: Vec<String> = mine.iter().map(|t| s.tabs.get(t).map_or("gone".to_owned(), |t| format!("{} {} on {}", if t.pin.is_some() || members.contains(&t.id) { "pin" } else { "tab" }, if t.page.has_page() { "loaded" } else { "not loaded" }, dup_page(&t.url).unwrap_or_else(|| "?".into())))).collect();
    let group = s.groups.values().filter(|g| g.name == "Errands").map(|g| format!("{} tabs", g.tab_ids.len())).collect::<Vec<_>>();
    let profile = me.rig.p[b].clone();
    let twice_in = |s: &ardia_state::BrowserState| wins.iter().any(|w| { let keys: Vec<&str> = s.windows[w].tab_ids.iter().filter_map(|id| s.tabs.get(id)).filter(|t| t.profile_id == profile).map(|t| t.pin_key()).collect(); keys.iter().enumerate().any(|(i, k)| keys[..i].contains(k)) });
    let keys_twice = twice_in(&s);
    let reach = (0..many).filter(|w| *w == 0 || at.contains(w)).map(|w| format!("from {}: {}", w + 1, reaches_others(&s, &wins, w))).collect::<Vec<_>>().join("; ");
    let shape_later = shape_word(&me.rig);
    for c in 0..3 { me.rig.restart(c); }
    me.turns(8, &[2, 1, 0]);
    let end = window_look(&me, b, &wins);
    let pins = |url: &str| -> Vec<usize> { (0..3).map(|c| pins_at(&me.rig, c, url)).collect() };
    let (x, other, one, four, five) = (pins(SPOTS[3]), pins(OTHER_PIN), pins(SPOTS[1]), pins(SPOTS[4]), pins(SPOTS[5]));
    let s = me.rig.m[b].store.snapshot();
    let tabs: Vec<usize> = wins.iter().map(|w| ordinary(&s, w, SPOTS[3]).len()).collect();
    let mut bad = Vec::new();
    if !active_same { bad.push("ANOTHER ACTIVE TAB"); }
    if lost_tabs > 0 { bad.push("ANOTHER TAB LOST"); }
    if twice_in(&s) { bad.push("TWO TABS ONE KEY AFTER A RESTART"); }
    if x == [0, 0, 0] { bad.push("X PIN GONE EVERYWHERE"); } else if x != [1, 1, 1] || wins.iter().any(|w| window_pins(&s, w, SPOTS[3]) != 1) { bad.push("X PIN NOT ONCE PER WINDOW"); }
    if what != 3 && other == [0, 0, 0] { bad.push("OTHER PIN GONE EVERYWHERE"); }
    if (how < 7 && !former && one == [0, 0, 0]) || (0..3).any(|c| four[c] + five[c] == 0) { bad.push("A PIN IN A FOLDER GONE"); }
    if what == 4 && pins(ADDED) == [0, 0, 0] { bad.push("ADDED PIN GONE EVERYWHERE"); }
    if how == 2 && pins(MATE) == [0, 0, 0] { bad.push("NEW PAGE IN THE FOLDER GONE EVERYWHERE"); }
    if ([1, 2, 3].contains(&how) || (11..15).contains(&how)) && (0..3).all(|c| group_named(&me.rig, c, &["Fresh"]).is_none()) { bad.push("NEW FOLDER GONE EVERYWHERE"); }
    if tabs.iter().any(|n| *n > 0) && x != [0, 0, 0] { bad.push("TWICE"); }
    if x[b] == 0 && tabs.iter().all(|n| *n == 0) && state != 5 { bad.push("PAGE GONE ON B"); }
    if fate.iter().any(|f| f == "gone") { bad.push("OPEN TAB GONE"); }
    if state == 5 && fate.iter().any(|f| !f.starts_with("tab") || !f.ends_with("on Y")) { bad.push("OTHER PAGE TAKEN"); }
    if state != 2 && fate.iter().any(|f| f.contains("not loaded")) { bad.push("OPEN TAB UNLOADED"); }
    if keys_twice { bad.push("TWO TABS ONE KEY"); }
    if soon != later { bad.push("KEEPS CHANGING"); }
    let closed = {
        let copy = if mine[0].as_str().is_empty() { None } else { let s = me.rig.m[b].store.snapshot(); let members = crate::adapters::pinned::pinned_members(&s); s.tabs.get(&mine[0]).filter(|t| t.pin.is_some() || members.contains(&t.id)).map(|t| t.id.clone()) };
        match copy {
            Some(tab) => { me.page(b, &tab, true); full(&me.rig, b, Action::CloseTabs { tabs: vec![tab], last_closes_window: false }); me.turns(6, &[2, 1, 0]); let all: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, SPOTS[3])).collect(); let s = me.rig.m[b].store.snapshot(); let here: Vec<usize> = wins.iter().map(|w| window_pins(&s, w, SPOTS[3])).collect(); if all != [1, 1, 1] || here.iter().any(|n| *n != 1) { bad.push("PIN GONE AFTER CLOSING THE COPY"); } format!("{all:?} {here:?}") }
            None => "no copy".into(),
        }
    };
    let verdict = if !did { "NOT REACHED step".to_owned() } else if bad.is_empty() { "right".to_owned() } else { bad.join(" + ") };
    format!("{verdict} | {label} | OWN ID IS THE KEY {own_key:?} | START {start} | NOW {now} | AFTER 4 {soon} | AFTER 15 {later} | END {end} | X {x:?} OTHER {other:?} | THE OPEN TAB {} | GROUP {group:?} | REACH {reach} | FORMER {group_was} -> {group_is} | ACTIVE SAME {active_same} | LOST {lost_tabs} | CLOSED {closed} | GAVE {} | SHAPE {shape_later}", fate.join(", "), given())
}

fn folder_rows(name: &str, ways: Vec<FolderWay>) {
    use rayon::prelude::*;
    show_rows(name, ways.par_iter().map(|w| std::panic::catch_unwind(|| folder_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn folder_second_table() {
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for h in [false, true] { for (d, e) in roles() { for off in [false, true] { for w in 0..4 { for a in 0..7 { for c in 0..5 { ways.push((k, h, d, e, off, w, a, c, 0, false)); } } } } } } }
    folder_rows("folder", ways);
}

#[test]
fn folder_shared_table() {
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in roles() { for off in [false, true] { for w in 0..3 { for a in 0..7 { for c in 0..5 { ways.push((k, false, d, e, off, w, a, c, 0, true)); } } } } } }
    folder_rows("folder", ways);
}

#[test]
fn folder_state_table() {
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for h in [false, true] { for (d, e) in roles() { for off in [false, true] { for w in [0, 3] { for a in [0, 1, 5, 6] { for c in 0..2 { for s in 1..7 { ways.push((k, h, d, e, off, w, a, c, s, false)); } } } } } } } }
    folder_rows("folder", ways);
}

#[test]
fn folder_removed_table() {
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for h in [false, true] { for (d, e) in roles() { for off in [false, true] { for w in 0..4 { for a in 7..15 { for c in [0, 2, 4] { ways.push((k, h, d, e, off, w, a, c, 0, false)); } } } } } } }
    folder_rows("folder", ways);
}

#[test]
fn folder_former_table() {
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for h in [false, true] { for (d, e) in roles() { for off in [false, true] { for w in 0..4 { for a in [0, 5, 6, 15] { for c in [0, 1, 2, 4] { for s in 7..9 { if s == 7 || w < 3 { ways.push((k, h, d, e, off, w, a, c, s, false)); } } } } } } } } }
    folder_rows("folder", ways);
}

#[derive(Clone, PartialEq)]
struct PinLook { key: String, kind: String, named: String, home: String }

thread_local! { static WANTED: std::cell::RefCell<Option<(String, Vec<PinLook>)>> = const { std::cell::RefCell::new(None) }; }

fn pin_looks(s: &ardia_state::BrowserState, profile: &ProfileId, window: &WindowId) -> Vec<PinLook> {
    let members = crate::adapters::pinned::pinned_members(s);
    let Some(w) = s.windows.get(window) else { return Vec::new() };
    let pins = w.tab_ids.iter().filter_map(|id| s.tabs.get(id)).filter(|t| t.profile_id == *profile && (t.pin.is_some() || members.contains(&t.id)));
    pins.map(|t| {
        let mut folders: Vec<String> = Vec::new();
        let mut at = s.group_of(t.id.as_str()).cloned();
        while let Some(g) = at {
            folders.push(g.name.clone());
            at = g.parent_id.as_ref().and_then(|p| s.groups.get(p)).cloned();
        }
        folders.reverse();
        let kind = if !folders.is_empty() { format!("in {}", folders.join(">")) } else if t.pin.as_ref().is_some_and(|p| p.is_tile()) { "Top App".to_owned() } else { "row".to_owned() };
        PinLook { key: t.pin_key().to_owned(), kind, named: format!("{:?} {:?}", t.custom_title, t.custom_icon), home: t.pin_home().trim_end_matches('/').to_owned() }
    }).collect()
}

fn want_from(rig: &Rig, d: usize, x: &TabId) {
    let s = rig.m[d].store.snapshot();
    let key = s.tabs.get(x).map(|t| t.pin_key().to_owned()).unwrap_or_default();
    let looks = rig.windows(d).first().map(|w| pin_looks(&s, &rig.p[d], w)).unwrap_or_default();
    WANTED.with(|w| *w.borrow_mut() = Some((key, looks)));
}

fn shape_off(rig: &Rig) -> Vec<&'static str> {
    let Some((x, want)) = WANTED.with(|w| w.borrow().clone()) else { return vec!["NOTHING TO COMPARE WITH"] };
    let mut off: std::collections::BTreeSet<&'static str> = Default::default();
    for c in 0..3 {
        let s = rig.m[c].store.snapshot();
        let shown = s.windows.values().filter(|w| w.kind == ardia_state::windows::WindowKind::Main && w.tab_ids.iter().any(|t| s.tabs.get(t).is_some_and(|t| t.profile_id == rig.p[c])));
        for w in shown {
            let got = pin_looks(&s, &rig.p[c], &w.id);
            for g in &got {
                let Some(a) = want.iter().find(|a| a.key == g.key) else { if g.key != x { off.insert("A PIN NOBODY EXPECTS"); } continue };
                let is_x = g.key == x;
                if a.kind != g.kind { off.insert(if is_x { "X IS ANOTHER KIND" } else { "ANOTHER PIN IS ANOTHER KIND" }); }
                if a.named != g.named { off.insert(if is_x { "X HAS ANOTHER NAME OR ICON" } else { "ANOTHER PIN HAS ANOTHER NAME OR ICON" }); }
                if a.home != g.home { off.insert(if is_x { "X HAS ANOTHER ADDRESS" } else { "ANOTHER PIN HAS ANOTHER ADDRESS" }); }
            }
            let both = |of: &[PinLook], other: &[PinLook], skip_x: bool| -> Vec<String> { of.iter().filter(|l| other.iter().any(|o| o.key == l.key) && !(skip_x && l.key == x)).map(|l| l.key.clone()).collect() };
            if both(&got, &want, true) != both(&want, &got, true) { off.insert("OTHER PINS IN ANOTHER ORDER"); } else if both(&got, &want, false) != both(&want, &got, false) { off.insert("X IS AT ANOTHER PLACE"); }
        }
    }
    off.into_iter().collect()
}

fn shape_word(rig: &Rig) -> String { let off = shape_off(rig); if off.is_empty() { "as wanted".into() } else { off.join(" + ") } }

const LAYOUT: [&str; 10] = ["tab in the second window, the first in front", "tab in another profile's window in front", "tab in another profile's window behind", "tab in the second window, another profile's window in front", "tab in another profile's window in front, two own windows behind", "tab in the second window, another profile's window with its own page in front", "tab behind the other profile's page in its window in front", "tab behind the other profile's page in its window behind", "tab behind the other profile's page in its window in front, two own windows behind", "tab in the third window, the first own window second, another profile's window with its own page in front"];
const SPLIT_AS: [&str; 5] = ["", "split view, X left and active", "split view, X left, the other page active", "split view, X right and active", "split view, X right, the other page active"];
const PARTNER: &str = "https://partner.example/";
const NAMED: [&str; 3] = ["no own name", "own name and icon before", "own name and icon while it comes back"];

fn give_name(me: &Shared, c: usize, title: &str, icon: &str) -> bool {
    me.rig.find(c, SPOTS[3]).is_some_and(|tab| full(&me.rig, c, Action::RenameTab { tab: tab.clone(), title: Some(title.into()) }) && full(&me.rig, c, Action::SetTabIcon { tab, icon: Some(icon.into()) }))
}

fn private_side(s: &ardia_state::BrowserState, profile: &ProfileId) -> Vec<String> {
    let mut all: Vec<String> = s.tabs.values().filter(|t| t.profile_id == *profile).map(|t| format!("{} {} {:?} {} {:?}", t.id, t.url, t.pin.is_some(), t.window_id, s.group_of(t.id.as_str()).map(|g| g.name.clone()))).collect();
    all.sort();
    all
}

fn bring_front(me: &Shared, b: usize, wins: &[WindowId], layout: usize, front: usize) {
    if layout == 9 { focus(me, b, &wins[0]); }
    focus(me, b, &wins[front]);
}

fn place_row(kind: usize, d: usize, e: usize, off: bool, how: usize, what: usize, named: usize, layout: usize, split: usize) -> String {
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} removes, {} brings it back, {} watches | {} | {} | {} | {} | {}", OWN[kind], n[e], n[d], n[b], if off { "sync off and on" } else { "only offline" }, LAYOUT[layout], RETURNS_AS[how], BESIDES[what], NAMED[named]);
    let label = if split > 0 { format!("{label} | {}", SPLIT_AS[split]) } else { label };
    WANTED.with(|w| *w.borrow_mut() = None);
    let mut me = match dup_start(kind, false) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    if !me.rig.pin(0, OTHER_PIN, "row") { return format!("NOT REACHED the other pin | {label}"); }
    if named == 1 && !give_name(&me, 0, "Post", "star") { return format!("NOT REACHED the name | {label}"); }
    me.turns(6, &[2, 1, 0]);
    let own = if matches!(layout, 0 | 3 | 4 | 5 | 8 | 9) { 2 } else { 1 };
    while me.rig.windows(b).len() < own { open_win(&me.rig.m[b].store, &me.rig.p[b], Some(&format!("https://front{}.example/", me.rig.windows(b).len()))); }
    let mut wins = me.rig.windows(b);
    let mut private = None;
    if layout > 0 {
        let store = me.rig.m[b].store.clone();
        let other = create_profile(&store, "Private");
        let window = open_win(&store, &other, Some("https://private.example/"));
        let made = store.dispatch(Action::NewTab { window: window.clone(), tab: NewTab { url: Some("https://private-pin.example/".into()), background: true, ..NewTab::default() } }).ok().and_then(|o| o.tab);
        if !made.is_some_and(|tab| store.dispatch(Action::SetPin { tab, pin: Some(TabPin::Row) }).is_ok()) { return format!("NOT REACHED the private pin | {label}"); }
        if !full(&me.rig, b, Action::NewTab { window: window.clone(), tab: NewTab { url: Some("https://guest.example/".into()), profile: Some(me.rig.p[b].clone()), background: true, ..NewTab::default() } }) { return format!("NOT REACHED the guest tab | {label}"); }
        wins.push(window);
        private = Some(other);
    }
    me.turns(6, &[2, 1, 0]);
    let at = match layout { 0 | 3 | 5 | 9 => 1, _ => wins.len() - 1 };
    let front = match layout { 0 | 2 | 7 => 0, _ => wins.len() - 1 };
    let there = [b, e];
    { let s = me.rig.m[b].store.snapshot(); if wins.iter().any(|w| window_pins(&s, w, SPOTS[3]) != 1) { return format!("NOT REACHED X in every window {:?} | {label}", wins.iter().map(|w| window_pins(&s, w, SPOTS[3])).collect::<Vec<_>>()); } }
    let Some(on_e) = me.rig.find(e, SPOTS[3]) else { return format!("NOT REACHED pin | {label}") };
    me.page(e, &on_e, true);
    for window in &wins {
        let s = me.rig.m[b].store.snapshot();
        let rest = s.windows[window].tab_ids.iter().find(|id| ["front", "filler", "guest"].iter().any(|u| s.tabs[*id].url.contains(u))).cloned();
        if let Some(tab) = rest { full(&me.rig, b, Action::ActivateTab { tab }); }
        if let Some(copy) = pin_in_window(&me, b, window, SPOTS[3]) { me.page(b, &copy, false); }
    }
    let Some(mine) = pin_in_window(&me, b, &wins[at], SPOTS[3]) else { return format!("NOT REACHED copy | {label}") };
    me.page(b, &mine, true);
    full(&me.rig, b, Action::ActivateTab { tab: mine.clone() });
    if layout > 4 {
        let s = me.rig.m[b].store.snapshot();
        let Some(tab) = s.windows[&wins[wins.len() - 1]].tab_ids.iter().find(|id| s.tabs[*id].url == "https://private.example/").cloned() else { return format!("NOT REACHED the private page | {label}") };
        full(&me.rig, b, Action::ActivateTab { tab });
    }
    bring_front(&me, b, &wins, layout, front);
    if off { me.rig.m[d].engine.stop(false); }
    dup_remove(&me, e);
    me.turns(4, &there);
    let left: Vec<usize> = { let s = me.rig.m[b].store.snapshot(); wins.iter().map(|w| ordinary(&s, w, SPOTS[3]).len()).collect() };
    if left != (0..wins.len()).map(|w| usize::from(w == at)).collect::<Vec<_>>() || !me.rig.m[b].store.snapshot().tabs.contains_key(&mine) { return format!("NOT REACHED only open there {left:?} | {label}"); }
    bring_front(&me, b, &wins, layout, front);
    if split > 0 {
        if !full(&me.rig, b, Action::NewTab { window: wins[at].clone(), tab: NewTab { url: Some(PARTNER.into()), profile: Some(me.rig.p[b].clone()), background: true, ..NewTab::default() } }) { return format!("NOT REACHED the other half | {label}"); }
        let s = me.rig.m[b].store.snapshot();
        let Some(half) = s.windows[&wins[at]].tab_ids.iter().find(|id| s.tabs[*id].url == PARTNER).cloned() else { return format!("NOT REACHED the other half | {label}") };
        let shown = s.windows[&wins[at]].active_tab().cloned();
        let tabs = if split < 3 { vec![mine.clone(), half.clone()] } else { vec![half.clone(), mine.clone()] };
        me.page(b, &half, true);
        if !full(&me.rig, b, Action::SplitTabs { tabs: tabs.clone(), orientation: ardia_state::model::Orientation::Horizontal }) { return format!("NOT REACHED split | {label}"); }
        let active = if layout > 5 && layout < 9 { shown } else if split % 2 == 1 { Some(mine.clone()) } else { Some(half) };
        if let Some(tab) = active { full(&me.rig, b, Action::ActivateTab { tab }); }
        bring_front(&me, b, &wins, layout, front);
        me.turns(2, &there);
        bring_front(&me, b, &wins, layout, front);
        let s = me.rig.m[b].store.snapshot();
        if s.split_of(mine.as_str()).is_none_or(|v| v.tab_ids() != tabs) || ordinary(&s, &wins[at], SPOTS[3]) != vec![mine.clone()] { return format!("NOT REACHED X in a split | {label}"); }
    }
    let split_look = |me: &Shared| -> String { let s = me.rig.m[b].store.snapshot(); s.split_of(mine.as_str()).map_or("none".to_owned(), |v| format!("{} {:?} {:?}", v.window_id, v.orientation, v.slots)) };
    let split_was = split_look(&me);
    if layout > 4 && private.as_ref() != Some(&me.rig.m[b].store.snapshot().windows[&wins[wins.len() - 1]].profile_id) { return format!("NOT REACHED a window of the other profile | {label}"); }
    let shown_in = |me: &Shared| -> Vec<Option<TabId>> { let s = me.rig.m[b].store.snapshot(); wins.iter().map(|w| s.windows.get(w).and_then(|w| w.active_tab().cloned())).collect() };
    let shown_was = shown_in(&me);
    let private_was = private.as_ref().map(|p| private_side(&me.rig.m[b].store.snapshot(), p));
    let start = window_look(&me, b, &wins);
    let Some(tab) = me.rig.find(d, SPOTS[3]) else { return format!("NOT REACHED pin on the returner | {label}") };
    let mut did = returned_as(&me, d, how);
    did &= besides(&me, d, what);
    if named == 2 { did &= give_name(&me, d, "Letters", "heart"); }
    want_from(&me.rig, d, &tab);
    if off { let _ = me.rig.m[d].engine.enter_phrase(&pstr(me.rig.folder.path()), &me.rig.m[e].words()); }
    me.cyc(d, 2);
    me.cyc(b, 1);
    let now = window_look(&me, b, &wins);
    me.turns(4, &[2, 1, 0]);
    let soon = window_look(&me, b, &wins);
    me.turns(11, &[2, 1, 0]);
    let later = window_look(&me, b, &wins);
    let s = me.rig.m[b].store.snapshot();
    let members = crate::adapters::pinned::pinned_members(&s);
    let fate = s.tabs.get(&mine).map_or("gone".to_owned(), |t| format!("{} {}{}", if t.pin.is_some() || members.contains(&t.id) { "pin" } else { "tab" }, if t.page.has_page() { "loaded" } else { "not loaded" }, if s.windows[&wins[at]].active_tab() == Some(&mine) { " active" } else { "" }));
    let same_key: Vec<usize> = { let key = WANTED.with(|w| w.borrow().as_ref().map(|w| w.0.clone()).unwrap_or_default()); wins.iter().map(|w| s.windows[w].tab_ids.iter().filter(|t| s.tabs.get(*t).is_some_and(|t| t.pin_key() == key)).count()).collect() };
    let reach = [0, at].iter().map(|w| reaches_others(&s, &wins, *w)).collect::<Vec<_>>().join("; ");
    let shape = shape_off(&me.rig);
    let split_same = split_look(&me) == split_was;
    let twice = |s: &ardia_state::BrowserState| wins.iter().enumerate().any(|(i, w)| { let there = ordinary(s, w, SPOTS[3]); if split > 0 && i == at { there != vec![mine.clone()] } else { !there.is_empty() } });
    let shown_same = shown_in(&me) == shown_was;
    let private_same = private.as_ref().map(|p| private_side(&s, p)) == private_was;
    for c in 0..3 { me.rig.restart(c); }
    me.turns(8, &[2, 1, 0]);
    let end = window_look(&me, b, &wins);
    let shape_end = shape_off(&me.rig);
    let split_end = split_look(&me);
    let x: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, SPOTS[3])).collect();
    let other: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, OTHER_PIN)).collect();
    let s = me.rig.m[b].store.snapshot();
    let mut bad: Vec<&str> = Vec::new();
    if x == [0, 0, 0] { bad.push("X PIN GONE EVERYWHERE"); } else {
        if x != [1, 1, 1] || wins.iter().any(|w| window_pins(&s, w, SPOTS[3]) != 1) { bad.push("X PIN NOT ONCE PER WINDOW"); }
        if twice(&s) { bad.push(if split > 0 { "ORDINARY TABS NOT AS BEFORE" } else { "TWICE" }); }
        if split == 0 && same_key.iter().any(|n| *n != 1) { bad.push("A COPY LEFT OVER"); }
        bad.extend(shape.iter());
        if shape != shape_end { bad.push("OTHER SHAPE AFTER A RESTART"); }
    }
    if other == [0, 0, 0] { bad.push("OTHER PIN GONE EVERYWHERE"); }
    if !fate.contains(" loaded") || ((layout < 6 || layout == 9) && split % 2 == 1 && !fate.contains("active")) || ((layout < 6 || layout == 9) && split == 0 && !fate.contains("active")) { bad.push("OPEN TAB GONE, UNLOADED OR NOT ACTIVE"); }
    if !split_same { bad.push("THE SPLIT CHANGED"); }
    if split_end != split_was { bad.push("ANOTHER SPLIT AFTER A RESTART"); }
    if !shown_same { bad.push("ANOTHER TAB SHOWN"); }
    if !private_same { bad.push("THE OTHER PROFILE CHANGED"); }
    if soon != later { bad.push("KEEPS CHANGING"); }
    let verdict = if !did { "NOT REACHED step".to_owned() } else if bad.is_empty() { "right".to_owned() } else { bad.join(" + ") };
    let looks = wins.iter().map(|w| pin_looks(&s, &me.rig.p[b], w).iter().filter(|l| l.home == SPOTS[3].trim_end_matches('/')).map(|l| format!("{} {}", l.kind, l.named)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join(" / ");
    format!("{verdict} | {label} | START {start} | NOW {now} | AFTER 4 {soon} | AFTER 15 {later} | END {end} | X {x:?} OTHER {other:?} | THE OPEN TAB {fate} | SPLIT {split_was} THEN {split_end} | SAME KEY {same_key:?} | X IS {looks} | SHAPE {} | END SHAPE {} | REACH {reach} | GAVE {}", shape.join(" + "), shape_end.join(" + "), given())
}

fn place_split_rows(shapes: &[(usize, usize)]) {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in roles() { for off in [false, true] { for a in [0, 1, 5, 6] { for c in [0, 2] { for i in [0, 2] { for (l, x) in shapes { ways.push((k, d, e, off, a, c, i, *l, *x)); } } } } } } }
    show_rows("place", ways.par_iter().map(|w| std::panic::catch_unwind(|| place_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7, w.8)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

fn place_rows(layouts: &[usize]) {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in roles() { for off in [false, true] { for a in [0, 1, 5, 6] { for c in [0, 2] { for i in 0..3 { for l in layouts { ways.push((k, d, e, off, a, c, i, *l)); } } } } } } }
    show_rows("place", ways.par_iter().map(|w| std::panic::catch_unwind(|| place_row(w.0, w.1, w.2, w.3, w.4, w.5, w.6, w.7, 0)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn place_table() { place_rows(&[0, 1, 2, 3, 4]); }

#[test]
fn place_other_table() { place_rows(&[5, 6, 7, 8]); }

#[test]
fn place_split_table() { place_split_rows(&[(0, 1), (0, 2), (0, 3), (0, 4), (5, 1), (5, 2), (5, 3), (5, 4), (6, 1), (6, 3)]); }

#[test]
fn place_third_table() { place_rows(&[9]); place_split_rows(&[(9, 1), (9, 2), (9, 3), (9, 4)]); }

const HALF: [&str; 2] = ["X is the left half", "X is the right half"];
const SPLIT_WHEN: [&str; 4] = ["split after the pin was removed", "split before the pin was removed", "split only after the pin came back", "split after the pin was removed and undone before it came back"];
const SPLIT_END: [&str; 5] = ["the split stays", "X is closed", "the other half is closed", "the split is undone", "X is taken out of the split"];
const FRONT_IN: [&str; 2] = ["one window", "two windows, X in the front one"];

fn split_with_partner(me: &Shared, b: usize, window: &WindowId, right: usize) -> Option<TabId> {
    if !full(&me.rig, b, Action::NewTab { window: window.clone(), tab: NewTab { url: Some(PARTNER.into()), profile: Some(me.rig.p[b].clone()), background: true, ..NewTab::default() } }) { return None; }
    let s = me.rig.m[b].store.snapshot();
    let half = s.windows[window].tab_ids.iter().find(|id| s.tabs[*id].url == PARTNER).cloned()?;
    let mine = pin_in_window(me, b, window, SPOTS[3]).or_else(|| ordinary(&s, window, SPOTS[3]).first().cloned())?;
    me.page(b, &half, true);
    let tabs = if right == 1 { vec![half.clone(), mine.clone()] } else { vec![mine.clone(), half.clone()] };
    if !full(&me.rig, b, Action::SplitTabs { tabs, orientation: ardia_state::model::Orientation::Horizontal }) { return None; }
    full(&me.rig, b, Action::ActivateTab { tab: mine });
    Some(half)
}

fn split_ordinary(me: &Shared, b: usize, window: &WindowId, mine: &TabId, right: usize) -> Option<TabId> {
    if !full(&me.rig, b, Action::NewTab { window: window.clone(), tab: NewTab { url: Some(PARTNER.into()), profile: Some(me.rig.p[b].clone()), background: true, ..NewTab::default() } }) { return None; }
    let s = me.rig.m[b].store.snapshot();
    let half = s.windows[window].tab_ids.iter().find(|id| s.tabs[*id].url == PARTNER).cloned()?;
    me.page(b, &half, true);
    let tabs = if right == 1 { vec![half.clone(), mine.clone()] } else { vec![mine.clone(), half.clone()] };
    if !full(&me.rig, b, Action::SplitTabs { tabs, orientation: ardia_state::model::Orientation::Horizontal }) { return None; }
    full(&me.rig, b, Action::ActivateTab { tab: mine.clone() });
    Some(half)
}

fn front_row(way: (usize, usize, usize, bool, usize, usize, usize, usize, usize)) -> String {
    let (kind, d, e, off, how, many, right, before, end) = way;
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} removes, {} brings it back, {} watches | {} | {} | {} | {} | {} | {}", OWN[kind], n[e], n[d], n[b], if off { "sync off and on" } else { "only offline" }, RETURNS_AS[how], FRONT_IN[many], HALF[right], SPLIT_WHEN[before], SPLIT_END[end]);
    WANTED.with(|w| *w.borrow_mut() = None);
    let mut me = match dup_start(kind, false) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    if !me.rig.pin(0, OTHER_PIN, "row") { return format!("NOT REACHED the other pin | {label}"); }
    me.turns(6, &[2, 1, 0]);
    while me.rig.windows(b).len() < many + 1 { open_win(&me.rig.m[b].store, &me.rig.p[b], Some(&format!("https://front{}.example/", me.rig.windows(b).len()))); }
    me.turns(6, &[2, 1, 0]);
    let wins = me.rig.windows(b);
    if wins.len() != many + 1 { return format!("NOT REACHED {} windows | {label}", wins.len()); }
    let there = [b, e];
    let Some(on_e) = me.rig.find(e, SPOTS[3]) else { return format!("NOT REACHED pin | {label}") };
    me.page(e, &on_e, true);
    for window in &wins {
        let s = me.rig.m[b].store.snapshot();
        let rest = s.windows[window].tab_ids.iter().find(|id| ["front", "filler"].iter().any(|u| s.tabs[*id].url.contains(u))).cloned();
        if let Some(tab) = rest { full(&me.rig, b, Action::ActivateTab { tab }); }
        if let Some(copy) = pin_in_window(&me, b, window, SPOTS[3]) { me.page(b, &copy, false); }
    }
    let Some(mine) = pin_in_window(&me, b, &wins[0], SPOTS[3]) else { return format!("NOT REACHED copy | {label}") };
    me.page(b, &mine, true);
    full(&me.rig, b, Action::ActivateTab { tab: mine.clone() });
    focus(&me, b, &wins[0]);
    let mut half = None;
    if before == 1 {
        half = split_with_partner(&me, b, &wins[0], right);
        if half.is_none() { return format!("NOT REACHED split | {label}"); }
        focus(&me, b, &wins[0]);
        me.turns(4, &[2, 1, 0]);
    }
    if off { me.rig.m[d].engine.stop(false); }
    dup_remove(&me, e);
    me.turns(4, &there);
    let left: Vec<usize> = { let s = me.rig.m[b].store.snapshot(); wins.iter().map(|w| ordinary(&s, w, SPOTS[3]).len()).collect() };
    if left.first() != Some(&1) || left.iter().sum::<usize>() != 1 || !me.rig.m[b].store.snapshot().tabs.contains_key(&mine) { return format!("NOT REACHED only open in front {left:?} | {label}"); }
    if before == 0 || before == 3 {
        half = split_with_partner(&me, b, &wins[0], right);
        if half.is_none() { return format!("NOT REACHED split | {label}"); }
    }
    if before == 3 {
        let split = me.rig.m[b].store.snapshot().split_of(mine.as_str()).map(|v| v.id.clone());
        if !split.is_some_and(|split| full(&me.rig, b, Action::Unsplit { split })) { return format!("NOT REACHED undone | {label}"); }
        full(&me.rig, b, Action::ActivateTab { tab: mine.clone() });
    }
    focus(&me, b, &wins[0]);
    me.turns(2, &there);
    let split_of = |me: &Shared, half: &TabId| -> Option<(ardia_state::SplitId, String)> { let s = me.rig.m[b].store.snapshot(); s.split_of(mine.as_str()).map(|v| (v.id.clone(), format!("{:?} {:?}", v.orientation, v.tab_ids().iter().map(|t| if *t == mine { "X" } else if t == half { "other" } else { "?" }).collect::<Vec<_>>()))) };
    let split_was = half.as_ref().and_then(|half| split_of(&me, half));
    if split_was.is_some() != (before < 2) { return format!("NOT REACHED the split as planned | {label}"); }
    let start = window_look(&me, b, &wins);
    let Some(tab) = me.rig.find(d, SPOTS[3]) else { return format!("NOT REACHED pin on the returner | {label}") };
    let kept = { let key = me.rig.m[d].store.snapshot().tabs[&tab].pin_key().to_owned(); let s = me.rig.m[b].store.snapshot(); let x = &s.tabs[&mine]; match &x.pin_key { Some(k) if *k == key => "the pin's key", Some(_) => "another key", None if x.id.as_str() == key => "its own id, which is the pin's key", None => "no key" } };
    let did = returned_as(&me, d, how);
    want_from(&me.rig, d, &tab);
    if off { let _ = me.rig.m[d].engine.enter_phrase(&pstr(me.rig.folder.path()), &me.rig.m[e].words()); }
    me.cyc(d, 2);
    me.cyc(b, 1);
    me.turns(6, &[2, 1, 0]);
    let back = window_look(&me, b, &wins);
    let returned: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, SPOTS[3])).collect();
    if before == 2 {
        let at_front = pin_in_window(&me, b, &wins[0], SPOTS[3]);
        let known = me.rig.m[b].store.snapshot().tabs.contains_key(&mine);
        half = if known && at_front.as_ref() != Some(&mine) { split_ordinary(&me, b, &wins[0], &mine, right) } else { split_with_partner(&me, b, &wins[0], right) };
        me.turns(4, &[2, 1, 0]);
    }
    let Some(half) = half else { return format!("NOT REACHED half | {label}") };
    let split_now = split_of(&me, &half);
    let split_same = match before { 0 | 1 => split_now.as_ref().map(|s| &s.1) == split_was.as_ref().map(|s| &s.1), 2 => split_now.is_some(), _ => split_now.is_none() };
    let shape = shape_off(&me.rig);
    let is_pin = |me: &Shared, t: &TabId| -> &'static str { let s = me.rig.m[b].store.snapshot(); let members = crate::adapters::pinned::pinned_members(&s); s.tabs.get(t).map_or("gone", |tab| if tab.pin.is_some() || members.contains(&tab.id) { "pin" } else { "tab" }) };
    let (x_is, half_is) = (is_pin(&me, &mine), is_pin(&me, &half));
    let acted = match end {
        1 => full(&me.rig, b, Action::CloseTabs { tabs: vec![mine.clone()], last_closes_window: false }),
        2 => full(&me.rig, b, Action::CloseTabs { tabs: vec![half.clone()], last_closes_window: false }),
        3 => split_now.as_ref().is_some_and(|(split, _)| full(&me.rig, b, Action::Unsplit { split: split.clone() })),
        4 => full(&me.rig, b, Action::RemoveFromSplit { tab: mine.clone() }),
        _ => true,
    };
    let after = window_look(&me, b, &wins);
    let split_end = split_of(&me, &half);
    let (x_after, half_after) = (is_pin(&me, &mine), is_pin(&me, &half));
    me.turns(10, &[2, 1, 0]);
    for c in 0..3 { me.rig.restart(c); }
    me.turns(6, &[2, 1, 0]);
    let last = window_look(&me, b, &wins);
    let x: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, SPOTS[3])).collect();
    let other: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, OTHER_PIN)).collect();
    let shape_end = shape_off(&me.rig);
    let mut bad: Vec<&str> = Vec::new();
    if returned == [0, 0, 0] { bad.push("X PIN GONE EVERYWHERE"); } else if returned != [1, 1, 1] { bad.push("X PIN NOT ONCE PER WINDOW"); } else if x == [0, 0, 0] { bad.push("PIN GONE EVERYWHERE AFTER THE END"); } else if x != [1, 1, 1] { bad.push("PIN GONE SOMEWHERE AFTER THE END"); }
    if other != [1, 1, 1] { bad.push("OTHER PIN GONE EVERYWHERE"); }
    if x != [0, 0, 0] && !ordinary(&me.rig.m[b].store.snapshot(), &wins[0], SPOTS[3]).is_empty() { bad.push("TWICE"); }
    if !split_same { bad.push("THE SPLIT CHANGED"); }
    if x_after == "gone" && end != 1 { bad.push("OPEN TAB GONE"); }
    if half_after == "gone" && end != 2 { bad.push("OTHER HALF GONE"); }
    if half_is != "tab" && before != 2 { bad.push("OTHER HALF IS A PIN"); }
    if x != [0, 0, 0] && shape_end != shape { bad.push("OTHER SHAPE AFTER THE END"); }
    bad.extend(shape.iter());
    let verdict = if !did || !acted { format!("NOT REACHED step {did} {acted}") } else if bad.is_empty() { "right".to_owned() } else { bad.join(" + ") };
    format!("{verdict} | {label} | START {start} | X HAS {kept} | BACK {back} {returned:?} | X IS {x_is} THEN {x_after} | HALF {half_is} THEN {half_after} | AFTER THE END {after} | LAST {last} | X {x:?} OTHER {other:?} | SPLIT {} THEN {} THEN {} | SHAPE {} | END SHAPE {}", split_was.map_or("none".to_owned(), |s| s.1), split_now.map_or("none".to_owned(), |s| s.1), split_end.map_or("none".to_owned(), |s| s.1), shape.join(" + "), shape_end.join(" + "))
}

#[test]
fn front_split_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in roles() { for off in [false, true] { for a in [0, 1, 5, 6] { for m in 0..2 { for r in 0..2 { for t in 0..4 { for z in 0..(if t == 3 { 2 } else { 5 }) { ways.push((k, d, e, off, a, m, r, t, z)); } } } } } } } }
    show_rows("frontsplit", ways.par_iter().map(|w| std::panic::catch_unwind(|| front_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

const GOES_TO: [(&str, Option<&str>, bool); 5] = [("stays on its page", None, true), ("only without the slash", Some("https://p3.example"), true), ("only a #part", Some("https://p3.example/#part"), false), ("another page of the site", Some("https://p3.example/chapter"), false), ("another site", Some("https://holiday.example/"), false)];

fn state_of(me: &Shared, c: usize, tab: &TabId) -> String {
    let s = me.rig.m[c].store.snapshot();
    let members = crate::adapters::pinned::pinned_members(&s);
    s.tabs.get(tab).map_or("gone".to_owned(), |t| format!("{} on {}", if t.pin.is_some() || members.contains(&t.id) { "pin" } else { "tab" }, t.url))
}

fn between_row(way: (usize, usize, usize, bool, usize, usize)) -> String {
    let (kind, d, e, off, how, goes) = way;
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let (word, page, takes) = GOES_TO[goes];
    let label = format!("{} | {} removes, {} brings it back, {} watches | {} | {} | between the two steps {word}", OWN[kind], n[e], n[d], n[b], if off { "sync off and on" } else { "only offline" }, RETURNS_AS[how]);
    WANTED.with(|w| *w.borrow_mut() = None);
    let mut me = match dup_start(kind, false) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    if !me.rig.pin(0, OTHER_PIN, "row") { return format!("NOT REACHED the other pin | {label}"); }
    me.turns(6, &[2, 1, 0]);
    while me.rig.windows(b).len() < 2 { open_win(&me.rig.m[b].store, &me.rig.p[b], Some("https://front1.example/")); }
    me.turns(6, &[2, 1, 0]);
    let wins = me.rig.windows(b);
    let Some(on_e) = me.rig.find(e, SPOTS[3]) else { return format!("NOT REACHED pin | {label}") };
    me.page(e, &on_e, true);
    for window in &wins {
        let s = me.rig.m[b].store.snapshot();
        let rest = s.windows[window].tab_ids.iter().find(|id| ["front", "filler"].iter().any(|u| s.tabs[*id].url.contains(u))).cloned();
        if let Some(tab) = rest { full(&me.rig, b, Action::ActivateTab { tab }); }
        if let Some(copy) = pin_in_window(&me, b, window, SPOTS[3]) { me.page(b, &copy, false); }
    }
    let Some(mine) = pin_in_window(&me, b, &wins[1], SPOTS[3]) else { return format!("NOT REACHED copy | {label}") };
    me.page(b, &mine, true);
    full(&me.rig, b, Action::ActivateTab { tab: mine.clone() });
    focus(&me, b, &wins[0]);
    if off { me.rig.m[d].engine.stop(false); }
    dup_remove(&me, e);
    me.turns(4, &[b, e]);
    focus(&me, b, &wins[0]);
    let left: Vec<usize> = { let s = me.rig.m[b].store.snapshot(); wins.iter().map(|w| ordinary(&s, w, SPOTS[3]).len()).collect() };
    if left != [0, 1] { return format!("NOT REACHED only open there {left:?} | {label}"); }
    let start = window_look(&me, b, &wins);
    let Some(tab) = me.rig.find(d, SPOTS[3]) else { return format!("NOT REACHED pin on the returner | {label}") };
    let did = returned_as(&me, d, how);
    want_from(&me.rig, d, &tab);
    if off { let _ = me.rig.m[d].engine.enter_phrase(&pstr(me.rig.folder.path()), &me.rig.m[e].words()); }
    let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    {
        let (hits, mine, window) = (hits.clone(), mine.clone(), wins[1].clone());
        *me.rig.m[b].engine.host().before_install.lock() = Some(Box::new(move |store: &ardia_state::BrowserStore| {
            let s = store.snapshot();
            let beside = window_pins(&s, &window, SPOTS[3]) == 1 && ordinary(&s, &window, SPOTS[3]).contains(&mine);
            if !beside || hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 { return; }
            if let Some(page) = page {
                let mut next = (*s).clone();
                if let Some(t) = std::sync::Arc::make_mut(&mut next.tabs).get_mut(&mine) { std::sync::Arc::make_mut(t).url = page.into(); }
                store.replace(next);
            }
        }));
    }
    me.cyc(d, 2);
    me.cyc(b, 1);
    let now = (window_look(&me, b, &wins), state_of(&me, b, &mine));
    me.turns(6, &[2, 1, 0]);
    let hit = hits.load(std::sync::atomic::Ordering::SeqCst);
    *me.rig.m[b].engine.host().before_install.lock() = None;
    me.turns(6, &[2, 1, 0]);
    let later = (window_look(&me, b, &wins), state_of(&me, b, &mine));
    let shape = shape_off(&me.rig);
    let loaded = me.rig.m[b].store.snapshot().tabs.get(&mine).is_some_and(|t| t.page.has_page());
    for c in 0..3 { me.rig.restart(c); }
    me.turns(6, &[2, 1, 0]);
    let end = (window_look(&me, b, &wins), state_of(&me, b, &mine));
    let x: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, SPOTS[3])).collect();
    let s = me.rig.m[b].store.snapshot();
    let mut bad: Vec<&str> = Vec::new();
    if x == [0, 0, 0] { bad.push("X PIN GONE EVERYWHERE"); } else if wins.iter().any(|w| window_pins(&s, w, SPOTS[3]) != 1) { bad.push("X PIN NOT ONCE PER WINDOW"); }
    let is_pin = later.1.starts_with("pin");
    if later.1 == "gone" { bad.push("OPEN TAB GONE"); } else if takes && !is_pin { bad.push("STAYED A TAB"); } else if !takes && is_pin { bad.push("BECAME THE PIN ON ANOTHER PAGE"); }
    if let Some(page) = page { if !later.1.trim_end_matches('/').ends_with(page.trim_end_matches('/')) { bad.push("ITS PAGE WAS TAKEN"); } }
    if !loaded { bad.push("OPEN TAB UNLOADED"); }
    if later.1.split(' ').next() != end.1.split(' ').next() { bad.push("OTHER AFTER A RESTART"); }
    let verdict = if !did { "NOT REACHED step".to_owned() } else if x != [0, 0, 0] && hit == 0 { "NOT REACHED between the steps".to_owned() } else if bad.is_empty() { "right".to_owned() } else { bad.join(" + ") };
    format!("{verdict} | {label} | START {start} | NOW {} , {} | LATER {} , {} | END {} , {} | X {x:?} | BETWEEN {hit} | SHAPE {}", now.0, now.1, later.0, later.1, end.0, end.1, shape.join(" + "))
}

#[test]
fn between_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in roles() { for off in [false, true] { for a in [0, 1, 5, 6] { for g in 0..5 { ways.push((k, d, e, off, a, g)); } } } } }
    show_rows("between", ways.par_iter().map(|w| std::panic::catch_unwind(|| between_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

const SAME_SITE: &str = "https://p3.example/second";
const UNDOES: [&str; 2] = ["no undo", "undo"];

fn tidied(me: &Shared, c: usize, window: &WindowId, scope: ardia_state::tidy::TidyScope) -> Option<ardia_state::tidy::Tidied> {
    let s = me.rig.m[c].store.snapshot();
    let plan = ardia_state::tidy::tidy_plan_in(&s, window.as_str(), Some(&me.rig.p[c]), scope)?;
    let tidied = ardia_state::tidy::tidied_in(&s, window.as_str(), &plan, scope)?;
    let act = match scope { ardia_state::tidy::TidyScope::Tabs => Action::TidyTabs { window: window.clone(), profile: Some(me.rig.p[c].clone()) }, _ => Action::TidyPins { window: window.clone() } };
    full(&me.rig, c, act).then_some(tidied)
}

fn where_is(me: &Shared, c: usize, tab: &TabId) -> String { let s = me.rig.m[c].store.snapshot(); format!("{} in {}", state_of(me, c, tab).split(' ').next().unwrap_or_default(), s.group_of(tab.as_str()).map_or("no group".to_owned(), |g| format!("{} {}", if g.pinned { "folder" } else { "group" }, g.name))) }

fn untidy_tabs_row(way: (usize, usize, usize, bool, usize, usize)) -> String {
    let (kind, d, e, off, how, undo) = way;
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} removes, {} brings it back, {} tidies its tabs | {} | {} | {}", OWN[kind], n[e], n[d], n[b], if off { "sync off and on" } else { "only offline" }, RETURNS_AS[how], UNDOES[undo]);
    let mut me = match dup_start(kind, false) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    if !me.rig.pin(0, OTHER_PIN, "row") { return format!("NOT REACHED the other pin | {label}"); }
    me.turns(6, &[2, 1, 0]);
    let Some(window) = me.rig.windows(b).first().cloned() else { return format!("NOT REACHED window | {label}") };
    let (Some(mine), Some(on_e)) = (me.rig.find(b, SPOTS[3]), me.rig.find(e, SPOTS[3])) else { return format!("NOT REACHED pin | {label}") };
    me.page(e, &on_e, true);
    me.page(b, &mine, true);
    full(&me.rig, b, Action::ActivateTab { tab: mine.clone() });
    if off { me.rig.m[d].engine.stop(false); }
    dup_remove(&me, e);
    me.turns(4, &[b, e]);
    if !state_of(&me, b, &mine).starts_with("tab") { return format!("NOT REACHED an ordinary tab {} | {label}", state_of(&me, b, &mine)); }
    if !full(&me.rig, b, Action::NewTab { window: window.clone(), tab: NewTab { url: Some(SAME_SITE.into()), background: true, ..NewTab::default() } }) { return format!("NOT REACHED a second page | {label}"); }
    let Some(tidied) = tidied(&me, b, &window, ardia_state::tidy::TidyScope::Tabs) else { return format!("NOT REACHED tidy | {label}") };
    if !tidied.moved.contains(&mine) { return format!("NOT REACHED X tidied | {label}"); }
    let after_tidy = where_is(&me, b, &mine);
    me.turns(2, &[b, e]);
    let did = returned_as(&me, d, how);
    if off { let _ = me.rig.m[d].engine.enter_phrase(&pstr(me.rig.folder.path()), &me.rig.m[e].words()); }
    me.cyc(d, 2);
    me.cyc(b, 1);
    me.turns(4, &[2, 1, 0]);
    let back = where_is(&me, b, &mine);
    let returned: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, SPOTS[3])).collect();
    let offered = ardia_state::tidy::can_undo_tidy(&me.rig.m[b].store.snapshot(), &tidied);
    let undone = undo == 1 && offered && full(&me.rig, b, Action::UntidyTabs { tidied });
    let after = where_is(&me, b, &mine);
    me.turns(10, &[2, 1, 0]);
    for c in 0..3 { me.rig.restart(c); }
    me.turns(4, &[2, 1, 0]);
    let x: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, SPOTS[3])).collect();
    let verdict = if !did { "NOT REACHED step" } else if returned == [0, 0, 0] { "X PIN NEVER CAME BACK" } else if x == [0, 0, 0] { "PIN GONE EVERYWHERE AFTER THE UNDO" } else if x != returned { "OTHER PINS THAN BEFORE THE UNDO" } else { "right" };
    format!("{verdict} | {label} | TIDIED {after_tidy} | BACK {back} {returned:?} | OFFERED {offered} UNDONE {undone} | AFTER {after} | X {x:?}")
}

fn untidy_pins_row(way: (usize, usize, usize, bool, usize)) -> String {
    let (kind, b, e, open, undo) = way;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} tidies its pins, {} removes X | X {} there | {}", OWN[kind], n[b], n[e], if open { "is open" } else { "sleeps" }, UNDOES[undo]);
    let mut me = match dup_start(kind, false) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    if !me.rig.pin(0, SAME_SITE, "row") { return format!("NOT REACHED a second pin | {label}"); }
    me.turns(8, &[2, 1, 0]);
    let Some(window) = me.rig.windows(b).first().cloned() else { return format!("NOT REACHED window | {label}") };
    let Some(mine) = me.rig.find(b, SPOTS[3]) else { return format!("NOT REACHED pin | {label}") };
    me.page(b, &mine, open);
    if open { full(&me.rig, b, Action::ActivateTab { tab: mine.clone() }); }
    let Some(tidied) = tidied(&me, b, &window, ardia_state::tidy::TidyScope::Pins) else { return format!("NOT REACHED tidy | {label}") };
    if !tidied.moved.contains(&mine) { return format!("NOT REACHED X tidied | {label}"); }
    let after_tidy = where_is(&me, b, &mine);
    me.turns(6, &[2, 1, 0]);
    dup_remove(&me, e);
    me.turns(6, &[2, 1, 0]);
    let gone: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, SPOTS[3])).collect();
    let left = where_is(&me, b, &mine);
    let offered = ardia_state::tidy::can_undo_tidy(&me.rig.m[b].store.snapshot(), &tidied);
    let undone = undo == 1 && offered && full(&me.rig, b, Action::UntidyTabs { tidied });
    let after = where_is(&me, b, &mine);
    me.turns(10, &[2, 1, 0]);
    for c in 0..3 { me.rig.restart(c); }
    me.turns(4, &[2, 1, 0]);
    let x: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, SPOTS[3])).collect();
    let second: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, SAME_SITE)).collect();
    let verdict = if gone != [0, 0, 0] { "NOT REACHED removed everywhere" } else if x != [0, 0, 0] { "THE REMOVED PIN IS BACK" } else if second != [1, 1, 1] { "THE SECOND PIN IS NOT ONCE EVERYWHERE" } else { "right" };
    format!("{verdict} | {label} | TIDIED {after_tidy} | REMOVED {left} {gone:?} | OFFERED {offered} UNDONE {undone} | AFTER {after} | X {x:?} SECOND {second:?}")
}

#[test]
fn untidy_table() {
    use rayon::prelude::*;
    let mut tabs = Vec::new();
    let mut pins = Vec::new();
    for k in [0, 1, 3] { for (d, e) in roles() { for u in 0..2 { for off in [false, true] { for a in [0, 1, 5, 6] { tabs.push((k, d, e, off, a, u)); } } for open in [false, true] { pins.push((k, d, e, open, u)); } } } }
    show_rows("untidytabs", tabs.par_iter().map(|w| std::panic::catch_unwind(|| untidy_tabs_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
    show_rows("untidypins", pins.par_iter().map(|w| std::panic::catch_unwind(|| untidy_pins_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

const LOADS: [(&str, Option<&str>, bool); 9] = [("nothing is loading", None, true), ("another site is loading", Some("https://holiday.example/"), false), ("another page of the site is loading", Some("https://p3.example/chapter"), false), ("only a #part is loading", Some("https://p3.example/#part"), false), ("only without the slash is loading", Some("https://p3.example"), true), ("the pin's own page is loading again", Some("https://p3.example/"), true), ("shows another page, the pin's page is loading", Some("https://p3.example/"), false), ("a clicked link is loading", Some("https://holiday.example/"), false), ("its own page is loading after a start", None, true)];
const LOAD_ENDS: [&str; 3] = ["then the page arrives", "then it's stopped and the old address is reported", "then it's stopped and no address is reported"];
const LOAD_WHEN: [&str; 3] = ["the pin comes back while it loads", "the pin comes back after that", "it begins between the two steps"];
const LOAD_IN: [&str; 5] = ["one window", "two windows, X in the front one", "two windows, X in the back one", "two windows, tabs shared", "one window, All Open Tabs on"];
const SHOWN_BEFORE: &str = "https://p3.example/before";

fn load_begins(store: &ardia_state::BrowserStore, tab: &TabId, load: usize) {
    let mut next = (*store.snapshot()).clone();
    if let Some(t) = std::sync::Arc::make_mut(&mut next.tabs).get_mut(tab) {
        let t = std::sync::Arc::make_mut(t);
        t.live.loading = load != 0;
        if (1..7).contains(&load) { t.live.navigation = LOADS[load].1.map(str::to_owned); }
    }
    store.replace(next);
}

fn load_ends(me: &Shared, c: usize, tab: &TabId, load: usize, end: usize) -> bool {
    let s = me.rig.m[c].store.snapshot();
    let Some(t) = s.tabs.get(tab) else { return true };
    let url = match end { 0 => Some(LOADS[load].1.unwrap_or(SPOTS[3]).to_owned()), 1 => Some(t.url.clone()), _ => None };
    full(&me.rig, c, Action::UpdatePage { tab: tab.clone(), update: ardia_state::actions::PageUpdate { url, loading: Some(false), ..Default::default() } })
}

fn loading_row(way: (usize, usize, usize, bool, usize, usize, usize, usize, usize)) -> String {
    let (kind, d, e, off, how, set, load, end, when) = way;
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let (word, target, takes) = LOADS[load];
    let label = format!("{} | {} removes, {} brings it back, {} watches | {} | {} | {} | {word} | {} | {}", OWN[kind], n[e], n[d], n[b], if off { "sync off and on" } else { "only offline" }, RETURNS_AS[how], LOAD_IN[set], LOAD_ENDS[end], LOAD_WHEN[when]);
    WANTED.with(|w| *w.borrow_mut() = None);
    let mut me = match dup_start(kind, set == 4) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    if !me.rig.pin(0, OTHER_PIN, "row") { return format!("NOT REACHED the other pin | {label}"); }
    me.turns(6, &[2, 1, 0]);
    if set == 3 && !full(&me.rig, b, Action::UpdateSettings { patch: ardia_state::settings::SettingsPatch::new().set("shareTabsAcrossWindows", true), from_sync: false }) { return format!("NOT REACHED sharing | {label}"); }
    let many = if (1..4).contains(&set) { 2 } else { 1 };
    while me.rig.windows(b).len() < many { open_win(&me.rig.m[b].store, &me.rig.p[b], Some("https://front1.example/")); }
    me.turns(6, &[2, 1, 0]);
    let wins = me.rig.windows(b);
    if wins.len() != many { return format!("NOT REACHED {} windows | {label}", wins.len()); }
    let at = usize::from(set == 2);
    let Some(on_e) = me.rig.find(e, SPOTS[3]) else { return format!("NOT REACHED pin | {label}") };
    me.page(e, &on_e, true);
    for window in &wins {
        let s = me.rig.m[b].store.snapshot();
        let rest = s.windows[window].tab_ids.iter().find(|id| ["front", "filler"].iter().any(|u| s.tabs[*id].url.contains(u))).cloned();
        if let Some(tab) = rest { full(&me.rig, b, Action::ActivateTab { tab }); }
        if let Some(copy) = pin_in_window(&me, b, window, SPOTS[3]) { me.page(b, &copy, false); }
    }
    let Some(mine) = pin_in_window(&me, b, &wins[at], SPOTS[3]) else { return format!("NOT REACHED copy | {label}") };
    me.page(b, &mine, true);
    full(&me.rig, b, Action::ActivateTab { tab: mine.clone() });
    focus(&me, b, &wins[0]);
    if off { me.rig.m[d].engine.stop(false); }
    dup_remove(&me, e);
    me.turns(4, &[b, e]);
    focus(&me, b, &wins[0]);
    if !state_of(&me, b, &mine).starts_with("tab") { return format!("NOT REACHED an ordinary tab {} | {label}", state_of(&me, b, &mine)); }
    if set < 3 {
        let s = me.rig.m[b].store.snapshot();
        let left: Vec<usize> = wins.iter().map(|w| ordinary(&s, w, SPOTS[3]).len()).collect();
        if left != (0..wins.len()).map(|w| usize::from(w == at)).collect::<Vec<_>>() { return format!("NOT REACHED only open there {left:?} | {label}"); }
    }
    if load == 6 {
        if !full(&me.rig, b, Action::UpdatePage { tab: mine.clone(), update: page_to(SHOWN_BEFORE) }) { return format!("NOT REACHED another page | {label}"); }
        me.turns(2, &[b, e]);
    }
    let mut did = true;
    if when < 2 { load_begins(&me.rig.m[b].store, &mine, load); }
    if when == 1 { did &= load_ends(&me, b, &mine, load, end); me.turns(1, &[b, e]); }
    let start = (window_look(&me, b, &wins), state_of(&me, b, &mine));
    let Some(tab) = me.rig.find(d, SPOTS[3]) else { return format!("NOT REACHED pin on the returner | {label}") };
    did &= returned_as(&me, d, how);
    want_from(&me.rig, d, &tab);
    if off { let _ = me.rig.m[d].engine.enter_phrase(&pstr(me.rig.folder.path()), &me.rig.m[e].words()); }
    let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    if when == 2 {
        let (hits, mine, window) = (hits.clone(), mine.clone(), wins[at].clone());
        *me.rig.m[b].engine.host().before_install.lock() = Some(Box::new(move |store: &ardia_state::BrowserStore| {
            let s = store.snapshot();
            let beside = window_pins(&s, &window, SPOTS[3]) == 1 && ordinary(&s, &window, SPOTS[3]).contains(&mine);
            if !beside || hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 { return; }
            load_begins(store, &mine, load);
        }));
    }
    me.cyc(d, 2);
    me.cyc(b, 1);
    *me.rig.m[b].engine.host().before_install.lock() = None;
    let hit = hits.load(std::sync::atomic::Ordering::SeqCst);
    me.turns(3, &[2, 1, 0]);
    let now = (window_look(&me, b, &wins), state_of(&me, b, &mine));
    if when != 1 { did &= load_ends(&me, b, &mine, load, end); }
    let after = (window_look(&me, b, &wins), state_of(&me, b, &mine));
    me.turns(8, &[2, 1, 0]);
    let later = (window_look(&me, b, &wins), state_of(&me, b, &mine));
    let left_set = me.rig.m[b].store.snapshot().tabs.get(&mine).is_some_and(|t| t.live.navigation.is_some());
    let shape = shape_off(&me.rig);
    for c in 0..3 { me.rig.restart(c); }
    me.turns(6, &[2, 1, 0]);
    let last = (window_look(&me, b, &wins), state_of(&me, b, &mine));
    let x: Vec<usize> = (0..3).map(|c| pins_at(&me.rig, c, SPOTS[3])).collect();
    let page = if end == 0 { target.unwrap_or(SPOTS[3]) } else if load == 6 { SHOWN_BEFORE } else { SPOTS[3] };
    let s = me.rig.m[b].store.snapshot();
    let is_there = |c: usize| { let s = me.rig.m[c].store.snapshot(); s.tabs.values().any(|t| t.url.trim_end_matches('/') == page.trim_end_matches('/')) };
    let mut bad: Vec<&str> = Vec::new();
    if x == [0, 0, 0] { bad.push("X PIN GONE EVERYWHERE"); } else if x != [1, 1, 1] || wins.iter().any(|w| window_pins(&s, w, SPOTS[3]) != 1) { bad.push("X PIN NOT ONCE PER WINDOW"); }
    if later.1 == "gone" { bad.push("OPEN TAB GONE"); }
    if !is_there(b) { bad.push("PAGE GONE ON B"); }
    if x != [0, 0, 0] {
        if takes && now.1.starts_with("tab") { bad.push("STAYED A TAB"); }
        if !takes && now.1.starts_with("pin") { bad.push("BECAME THE PIN WHILE LOADING ANOTHER PAGE"); }
        if later.1.starts_with("pin") && !later.1.trim_end_matches('/').ends_with(SPOTS[3].trim_end_matches('/')) { bad.push("ANOTHER PAGE IN THE PIN"); }
        if wins.iter().any(|w| !ordinary(&s, w, SPOTS[3]).is_empty()) { bad.push("TWICE"); }
    }
    if later.1.split(' ').next() != last.1.split(' ').next() { bad.push("OTHER AFTER A RESTART"); }
    let verdict = if !did { "NOT REACHED step".to_owned() } else if when == 2 && x != [0, 0, 0] && hit == 0 { "NOT REACHED between the steps".to_owned() } else if bad.is_empty() { "right".to_owned() } else { bad.join(" + ") };
    format!("{verdict} | {label} | START {} , {} | NOW {} , {} | AFTER {} , {} | LATER {} , {} | END {} , {} | X {x:?} | STILL SET {left_set} | BETWEEN {hit} | SHAPE {}", start.0, start.1, now.0, now.1, after.0, after.1, later.0, later.1, last.0, last.1, shape.join(" + "))
}

#[test]
fn loading_table() {
    use rayon::prelude::*;
    let mut cases: Vec<(usize, usize, usize, bool)> = vec![(0, 0, 0, false), (8, 0, 0, false)];
    for l in 1..6 { for (z, w) in [(0, 0), (1, 0), (2, 0), (1, 1), (2, 1)] { cases.push((l, z, w, false)); } }
    for z in 0..3 { cases.push((6, z, 0, false)); }
    for (z, w) in [(0, 0), (1, 0), (1, 1)] { cases.push((7, z, w, false)); }
    for l in [1, 2, 3, 4, 5, 7] { for z in 0..2 { cases.push((l, z, 2, true)); } }
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in [(0, 1), (1, 2), (2, 0)] { for off in [false, true] { for a in [0, 5, 6] { for set in 0..5 { for (l, z, w, back_only) in &cases { if !back_only || set == 2 { ways.push((k, d, e, off, a, set, *l, *z, *w)); } } } } } } }
    show_rows("loading", ways.par_iter().map(|w| std::panic::catch_unwind(|| loading_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

const OTHER_OWN: &str = "https://p3.example/chapter-2";
const FURTHER: [&str; 4] = ["https://p3.example/further-1", "https://p3.example/further-2", "https://p3.example/further-3", "https://p3.example/further-4"];
const CHOSEN: [&str; 2] = ["https://p3.example/chosen-1", "https://p3.example/chosen-2"];
const HOME_SHOWS: [&str; 3] = ["shows its own page", "shows another page, synced before", "went to another page while away"];
const BACK_TO: [&str; 6] = ["moved into a new folder", "moved out of its folder's list and into the same one again", "moved into a new folder inside Case", "moved into a new folder, loose later", "not moved, only browsed on", "taken out of the folder and put in again"];
const ORDERS: [&str; 7] = ["the returner syncs twice at once", "the returner once, then the watcher twice", "the returner once, then the remover twice", "the returner once, then the others in turn", "the returner once, again only after five rounds", "the returner once and never again", "the returner once, then everybody in turn"];
const HOME_BETWEEN: [&str; 8] = ["nothing in between", "the watcher goes on in the pin", "the remover goes on in the pin", "the watcher goes on again and again", "the watcher sets the shown page as its address", "the watcher sets a third page as its address", "both others go on to different pages", "the watcher returns the pin to its page"];

thread_local! { static CHOSE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) }; }

fn short(url: &str) -> String { let u = url.trim_start_matches("https://p3.example"); if u.is_empty() || u == "/" { "OWN".into() } else { u.trim_start_matches('/').into() } }

fn by_key(me: &Shared, c: usize, key: &str) -> Vec<TabId> {
    let s = me.rig.m[c].store.snapshot();
    let members = crate::adapters::pinned::pinned_members(&s);
    s.tabs.values().filter(|t| t.profile_id == me.rig.p[c] && t.pin_key() == key && (t.pin.is_some() || members.contains(&t.id))).map(|t| t.id.clone()).collect()
}

fn own_of(me: &Shared, c: usize, key: &str) -> String {
    let s = me.rig.m[c].store.snapshot();
    match by_key(me, c, key).as_slice() { [] => "no pin".into(), [one] => short(s.tabs[one].pin_home()), more => format!("{} pins", more.len()) }
}

fn shown_of(me: &Shared, c: usize, key: &str) -> String { let s = me.rig.m[c].store.snapshot(); by_key(me, c, key).first().map_or("-".into(), |t| short(&s.tabs[t].url)) }

fn record_of(me: &Shared, c: usize, name: &str) -> String {
    let engine = me.rig.m[c].engine.inner.lock();
    engine.scopes.values().find_map(|scope| scope.records.get(name).map(|r| if r.v.is_null() { "removed".to_owned() } else if let Some(u) = r.v.get("u").and_then(|u| u.as_str()) { short(u) } else { r.v.as_str().map_or("?".to_owned(), short) })).unwrap_or("none".into())
}

fn owns(me: &Shared, key: &str) -> String { (0..3).map(|c| own_of(me, c, key)).collect::<Vec<_>>().join("/") }

fn site_pins(me: &Shared) -> String {
    (0..3).map(|c| {
        let s = me.rig.m[c].store.snapshot();
        let members = crate::adapters::pinned::pinned_members(&s);
        let mut all: Vec<String> = s.tabs.values().filter(|t| t.profile_id == me.rig.p[c] && (t.pin.is_some() || members.contains(&t.id)) && t.pin_home().contains("p3.example")).map(|t| format!("{} in {}", short(t.pin_home()), s.group_of(t.id.as_str()).map_or("no folder".to_owned(), |g| g.name.clone()))).collect();
        all.sort();
        if all.is_empty() { "none".to_owned() } else { all.join("+") }
    }).collect::<Vec<_>>().join("/")
}

thread_local! { static FOLDERS_TOO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

fn raw_records(me: &Shared, c: usize) -> String {
    let engine = me.rig.m[c].engine.inner.lock();
    let mut all: Vec<String> = engine.scopes.values().flat_map(|scope| scope.records.iter().filter(|(k, _)| ["pin:", "pgh:", "pn"].iter().any(|p| k.starts_with(p))).map(|(k, r)| format!("{k}={} @{}", r.v, r.h)).collect::<Vec<_>>()).filter(|t| t.contains("p3.example") || t.contains("pin:g") || t.contains("pn") || t.contains("null")).collect();
    all.sort();
    all.join(" ; ")
}

fn step(me: &Shared, c: usize, key: &str, trace: &mut Vec<String>) {
    tabs_told(me, "before", key);
    me.cyc(c, 1);
    tabs_told(me, "after ", key);
    if FOLDERS_TOO.with(|f| f.get()) { trace.push(["A", "B", "C"][c].into()); println!("CASE homesstep {:02} {} synced | {}", trace.len(), ["A", "B", "C"][c], site_pins(me)); for r in raw_records(me, c).split(" ; ") { println!("CASE homesstep {:02} {} has | {r}", trace.len(), ["A", "B", "C"][c]); } return; }
    if trace.len() < 14 { trace.push(format!("{}: page {} own {} -> {}", ["A", "B", "C"][c], record_of(me, c, &format!("pin:t:{key}")), record_of(me, c, &format!("pgh:{key}")), owns(me, key))); }
}

fn brought_back(me: &Shared, d: usize, tab: &TabId, how: usize) -> bool {
    let named = |names: &[&str]| group_named(&me.rig, d, names);
    let tabs = vec![tab.clone()];
    let fresh = |me: &Shared| full(&me.rig, d, Action::GroupTabs { tabs: tabs.clone(), name: "Fresh".into(), pinned: true });
    match how {
        0 | 3 => fresh(me),
        1 => named(&["Case", "Team"]).zip(named(&["Shelf"])).is_some_and(|(case, shelf)| full(&me.rig, d, Action::DropIntoGroup { group: case, tabs: tabs.clone() }) && full(&me.rig, d, Action::DropIntoGroup { group: shelf, tabs: tabs.clone() })),
        2 => fresh(me) && group_named(&me.rig, d, &["Fresh"]).zip(named(&["Case", "Team"])).is_some_and(|(group, outer)| full(&me.rig, d, Action::MoveGroup { group, before: None, pinned: true, parent: Some(outer) })),
        4 => true,
        _ => named(&["Case", "Team"]).is_some_and(|group| full(&me.rig, d, Action::RemoveFromGroups { tabs: tabs.clone() }) && full(&me.rig, d, Action::DropIntoGroup { group, tabs: tabs.clone() })),
    }
}

fn homes_start(kind: usize, d: usize, b: usize, shows: usize, open: bool) -> Result<(Shared, TabId, String), String> {
    let me = dup_start(kind, false)?;
    if !me.rig.pin(0, OTHER_PIN, "row") || !into(&me.rig, 0, 3, &["Shelf"]) { return Err("NOT REACHED the folder".into()); }
    me.turns(8, &[2, 1, 0]);
    let Some(on_d) = me.rig.find(d, SPOTS[3]) else { return Err("NOT REACHED pin".into()) };
    let key = me.rig.m[d].store.snapshot().tabs[&on_d].pin_key().to_owned();
    if (0..3).any(|c| own_of(&me, c, &key) != "OWN" || me.rig.find(c, SPOTS[3]).is_none_or(|t| me.rig.m[c].store.snapshot().group_of(t.as_str()).is_none_or(|g| g.name != "Shelf"))) { return Err(format!("NOT REACHED in Shelf everywhere {}", owns(&me, &key))); }
    for c in 0..3 { if let Some(t) = me.rig.find(c, SPOTS[3]) { me.page(c, &t, c != b || open); if c == b && open { full(&me.rig, b, Action::ActivateTab { tab: t }); } } }
    if shows == 1 { if !me.go(d, &on_d, OTHER_OWN, false) { return Err("NOT REACHED another page".into()); } me.turns(6, &[2, 1, 0]); }
    Ok((me, on_d, key))
}

fn removed_everywhere(me: &Shared, e: usize, there: &[usize], key: &str) -> bool {
    for _ in 0..4 {
        let Some(tab) = by_key(me, e, key).first().cloned() else { break };
        let loose = me.rig.m[e].store.snapshot().tabs[&tab].pin.is_some();
        full(&me.rig, e, if loose { Action::SetPin { tab, pin: None } } else { Action::RemoveFromGroups { tabs: vec![tab] } });
    }
    me.turns(5, there);
    there.iter().all(|c| by_key(me, *c, key).is_empty())
}

fn in_between(me: &Shared, b: usize, e: usize, key: &str, what: usize, at: usize) -> bool {
    let go = |c: usize, page: &str| by_key(me, c, key).first().is_some_and(|t| me.go(c, t, page, false));
    match what {
        1 if at == 0 => go(b, FURTHER[0]),
        2 if at == 0 => go(e, FURTHER[0]),
        3 => go(b, FURTHER[at % 4]),
        4 if at == 0 => by_key(me, b, key).first().is_some_and(|t| { let url = me.rig.m[b].store.snapshot().tabs[t].url.clone(); CHOSE.with(|c| *c.borrow_mut() = Some(short(&url))); full(&me.rig, b, Action::SetPinnedUrl { tab: t.clone(), url: Some(url) }) }),
        5 if at == 0 => by_key(me, b, key).first().is_some_and(|t| full(&me.rig, b, Action::SetPinnedUrl { tab: t.clone(), url: Some(CHOSEN[0].into()) })),
        6 if at == 0 => go(b, FURTHER[0]) && go(e, FURTHER[1]),
        7 if at == 0 => by_key(me, b, key).first().is_some_and(|t| full(&me.rig, b, Action::ReturnToPinnedUrl { tab: t.clone() })),
        _ => true,
    }
}

fn homes_ending(mut me: Shared, who: &[usize], b: usize, key: &str, want: &[String], loose: Option<usize>, did: bool, came: bool, label: String, seen: String) -> String {
    let all = |me: &Shared| -> Vec<String> { who.iter().map(|c| own_of(me, *c, key)).collect() };
    let settled = all(&me);
    let mut bad: Vec<&str> = Vec::new();
    let gone = settled.iter().all(|h| h == "no pin");
    let wrong = |all: &[String]| all.iter().any(|h| !want.contains(h));
    if gone { bad.push("PIN GONE"); } else {
        if settled.iter().any(|h| h == "no pin" || h.ends_with("pins")) { bad.push("PIN NOT ONCE EVERYWHERE"); } else if wrong(&settled) { bad.push("OWN ADDRESS WRONG"); }
        if settled.windows(2).any(|x| x[0] != x[1]) { bad.push("COMPUTERS DIFFER"); }
    }
    let mut steps = vec![format!("SETTLED {}", settled.join("/"))];
    if !gone {
        if let Some(d) = loose {
            for _ in 0..4 { let Some(t) = by_key(&me, d, key).first().cloned() else { break }; if me.rig.m[d].store.snapshot().tabs[&t].pin.is_some() { break; } full(&me.rig, d, Action::DropPinnedRows { tabs: vec![t], before: None }); }
            me.turns(6, who);
            steps.push(format!("LOOSE {}", all(&me).join("/")));
            if wrong(&all(&me)) && !wrong(&settled) { bad.push("WRONG ONCE LOOSE"); }
        }
        let before = all(&me);
        let went = by_key(&me, b, key).first().is_some_and(|t| me.go(b, t, "https://p3.example/later", false));
        me.turns(6, who);
        let on = all(&me);
        if went && on != before { bad.push("CHANGED BY GOING ON"); }
        for c in who { if let Some(t) = by_key(&me, *c, key).first().cloned() { me.page(*c, &t, false); } }
        me.turns(2, who);
        let back = by_key(&me, b, key).first().cloned().is_some_and(|t| full(&me.rig, b, Action::ReturnToPinnedUrl { tab: t }));
        let lands = shown_of(&me, b, key);
        if back && !want.contains(&lands) { bad.push("BACK GOES ELSEWHERE"); }
        me.turns(4, who);
        for c in who { me.rig.restart(*c); }
        me.turns(6, who);
        let end = all(&me);
        if end != on { bad.push("OTHER AFTER A RESTART"); }
        steps.push(format!("GOING ON {} | BACK TO {lands} | END {}", on.join("/"), end.join("/")));
    }
    let verdict = if !did { "NOT REACHED step".to_owned() } else if !came && gone { "PIN STAYS REMOVED".to_owned() } else if bad.is_empty() { "right".to_owned() } else { bad.join(" + ") };
    format!("{verdict} | {label} | WANT {} | {} | {seen}", want.join(" or "), steps.join(" | "))
}

fn in_order(me: &Shared, d: usize, b: usize, e: usize, order: usize, what: usize, key: &str, trace: &mut Vec<String>) -> bool {
    let rounds: Vec<usize> = match order { 0 => vec![d], 1 => vec![b, b], 2 => vec![e, e], 3 => vec![b, e, b, e], 4 | 5 => [b, e].repeat(5), _ => vec![b, e, d] };
    step(me, d, key, trace);
    let is_out = |me: &Shared| !["removed", "none"].contains(&record_of(me, d, &format!("pin:t:{key}")).as_str());
    for _ in 0..2 { if !is_out(me) { step(me, d, key, trace); } }
    trace.push(format!("SENT {}", is_out(me)));
    if what == 0 { for c in rounds { step(me, c, key, trace); } return true; }
    step(me, b, key, trace);
    step(me, e, key, trace);
    let mut did = true;
    for (at, c) in rounds.into_iter().enumerate() { did &= in_between(me, b, e, key, what, at); step(me, c, key, trace); }
    did
}

fn homes_row(way: (usize, usize, usize, bool, usize, bool, usize, usize, usize)) -> String { homes_with(way, 0) }

const OLD_ON: [&str; 5] = ["", "older version on the returner", "older version on the watcher", "older version on the remover", "older version on both others"];

fn homes_with(way: (usize, usize, usize, bool, usize, bool, usize, usize, usize), old: usize) -> String {
    let (kind, d, e, off, shows, open, how, order, what) = way;
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} removes, {} brings it back, {} watches | {} | {} | {} | {} | {} | {}", OWN[kind], n[e], n[d], n[b], if off { "sync off and on" } else { "only offline" }, HOME_SHOWS[shows], if open { "open there" } else { "asleep there" }, BACK_TO[how], ORDERS[order], HOME_BETWEEN[what]);
    let label = if old > 0 { format!("{label} | {}", OLD_ON[old]) } else { label };
    let (mut me, on_d, key) = match homes_start(kind, d, b, shows, open) { Ok(x) => x, Err(e) => return format!("{e} | {label}") };
    match old { 1 => me.old[d] = true, 2 => me.old[b] = true, 3 => me.old[e] = true, 4 => { me.old[b] = true; me.old[e] = true; } _ => {} }
    if off { me.rig.m[d].engine.stop(false); }
    if !removed_everywhere(&me, e, &[b, e], &key) { return format!("NOT REACHED removal | {label}"); }
    let mut did = true;
    if shows == 2 { did &= me.go(d, &on_d, OTHER_OWN, false); }
    did &= brought_back(&me, d, &on_d, how);
    let local = own_of(&me, d, &key);
    let mut trace = Vec::new();
    if off { let _ = me.rig.m[d].engine.enter_phrase(&pstr(me.rig.folder.path()), &me.rig.m[e].words()); }
    did &= in_order(&me, d, b, e, order, what, &key, &mut trace);
    let who: Vec<usize> = if order == 5 { vec![b, e] } else { vec![d, b, e] };
    me.turns(6, &who);
    let want: Vec<String> = match what { 4 => vec![CHOSE.with(|c| c.borrow_mut().take()).unwrap_or("OWN".into())], 5 => vec![short(CHOSEN[0])], _ => vec!["OWN".into()] };
    let seen = format!("LOCAL AFTER THE MOVE {local} | TRACE {}", trace.join("; "));
    homes_ending(me, &who, b, &key, &want, (how == 3).then_some(if order == 5 { b } else { d }), did, how != 4, label, seen)
}

const SPECIAL: [&str; 6] = ["the watcher pins it anew, the other one never comes back", "the watcher pins it anew, then the other one brings it back", "removed and brought back twice", "two bring it back with different addresses", "two bring it back, only one with a chosen address", "the watcher pins it anew after going on"];

fn special_row(way: (usize, usize, usize, bool, usize, usize, usize)) -> String {
    let (kind, d, e, off, shows, case, order) = way;
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} removes, {} brings it back, {} watches | {} | {} | {} | {}", OWN[kind], n[e], n[d], n[b], if off { "sync off and on" } else { "only offline" }, HOME_SHOWS[shows], SPECIAL[case], ORDERS[order]);
    let (me, on_d, key) = match homes_start(kind, d, b, shows, true) { Ok(x) => x, Err(e) => return format!("{e} | {label}") };
    let two = matches!(case, 3 | 4);
    let on_b = by_key(&me, b, &key)[0].clone();
    let away: &[usize] = if two { &[d, b] } else { &[d] };
    if off { for c in away { me.rig.m[*c].engine.stop(false); } }
    let there: Vec<usize> = (0..3).filter(|c| !away.contains(c)).collect();
    if !removed_everywhere(&me, e, &there, &key) { return format!("NOT REACHED removal | {label}"); }
    let mut did = true;
    if shows == 2 { did &= me.go(d, &on_d, OTHER_OWN, false); }
    let mut trace = Vec::new();
    let words = me.rig.m[e].words();
    let joins = |c: usize| if off { let _ = me.rig.m[c].engine.enter_phrase(&pstr(me.rig.folder.path()), &words); };
    let mut watched = key.clone();
    let mut want = vec!["OWN".to_owned()];
    if matches!(case, 0 | 1 | 5) {
        if case == 5 { did &= me.go(b, &on_b, FURTHER[0], false); }
        want = vec![short(&me.rig.m[b].store.snapshot().tabs[&on_b].url)];
        did &= full(&me.rig, b, Action::GroupTabs { tabs: vec![on_b.clone()], name: "Again".into(), pinned: true });
        watched = me.rig.m[b].store.snapshot().tabs[&on_b].pin_key().to_owned();
        for c in [b, e, b, e] { step(&me, c, &watched, &mut trace); }
        if case == 1 { want.push("OWN".into()); }
    }
    if case == 2 {
        did &= brought_back(&me, d, &on_d, 0);
        joins(d);
        did &= in_order(&me, d, b, e, order, 0, &key, &mut trace);
        me.turns(6, &[d, b, e]);
        if off { me.rig.m[d].engine.stop(false); }
        if !removed_everywhere(&me, e, &[b, e], &key) { return format!("NOT REACHED second removal | {label}"); }
        did &= brought_back(&me, d, &on_d, 2);
    }
    if two {
        did &= full(&me.rig, d, Action::SetPinnedUrl { tab: on_d.clone(), url: Some(CHOSEN[0].into()) });
        if case == 3 { did &= full(&me.rig, b, Action::SetPinnedUrl { tab: on_b.clone(), url: Some(CHOSEN[1].into()) }); }
        did &= full(&me.rig, b, Action::GroupTabs { tabs: vec![on_b.clone()], name: "Again".into(), pinned: true });
        want = vec![short(CHOSEN[0]), if case == 3 { short(CHOSEN[1]) } else { "OWN".into() }];
        joins(b);
    }
    let who: Vec<usize> = if case == 0 || (order == 5 && case != 2) { vec![b, e] } else { vec![d, b, e] };
    if case != 0 {
        if !matches!(case, 2 | 5) || case == 1 { did &= brought_back(&me, d, &on_d, 0); }
        if case == 5 { did &= brought_back(&me, d, &on_d, 0); want.push("OWN".into()); }
        joins(d);
        did &= in_order(&me, d, b, e, order, 0, &watched, &mut trace);
    }
    if FOLDERS_TOO.with(|f| f.get()) { for _ in 0..3 { for c in &who { step(&me, *c, &watched, &mut trace); } } }
    me.turns(6, &who);
    let others = if watched != key { format!("OLD KEY {} | NEW KEY {} | EVERY PIN OF THE SITE {}", owns(&me, &key), owns(&me, &watched), site_pins(&me)) } else { format!("ONE KEY | EVERY PIN OF THE SITE {}", site_pins(&me)) };
    let watched = if who.iter().all(|c| by_key(&me, *c, &watched).is_empty()) { key.clone() } else { watched };
    homes_ending(me, &who, b, &watched, &want, None, did, true, label, format!("{others} | TRACE {}", trace.join("; ")))
}

fn known_row(way: (usize, usize, usize, bool, bool, usize, bool)) -> String {
    let (kind, d, e, by_goer, off, order, out) = way;
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} pins, {} is the other, {} brings it back | {} | {} | {} | {}", HAD[kind], n[b], n[e], n[d], if by_goer { "opened by the one that pins" } else { "opened by the other" }, if off { "sync off and on" } else { "only offline" }, ORDERS[order], if out { "taken out of the folder and put in again" } else { "moved straight into the other folder" });
    let me = match Shared::new(kind, [false; 3]) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    let opener = if by_goer { b } else { e };
    let Some(window) = me.rig.windows(opener).first().cloned() else { return format!("NOT REACHED window | {label}") };
    if !full(&me.rig, opener, Action::NewTab { window, tab: NewTab { url: Some(N_PAGE.into()), background: true, ..NewTab::default() } }) { return format!("NOT REACHED new tab | {label}"); }
    me.turns(6, &[opener, 2, 1, 0]);
    if (0..3).any(|c| me.tabs_at(c, N_PAGE).len() != 1) { return format!("NOT REACHED one shared tab | {label}"); }
    let shared: Vec<TabId> = (0..3).map(|c| me.tabs_at(c, N_PAGE)[0].clone()).collect();
    for c in [d, e] { me.page(c, &shared[c], true); }
    let mut did = me.go(b, &shared[b], Y_PAGE, false);
    did &= group_named(&me.rig, b, &["Shelf"]).is_some_and(|group| full(&me.rig, b, Action::SetPin { tab: shared[b].clone(), pin: Some(TabPin::Row) }) && full(&me.rig, b, Action::DropIntoGroup { group, tabs: vec![shared[b].clone()] }));
    let key = me.rig.m[b].store.snapshot().tabs[&shared[b]].pin_key().to_owned();
    me.cyc(b, 2);
    me.cyc(e, 1);
    me.cyc(d, 1);
    me.turns(10, &[2, 1, 0]);
    let first = format!("{} showing {}", owns(&me, &key), (0..3).map(|c| shown_of(&me, c, &key)).collect::<Vec<_>>().join("/"));
    if (0..3).any(|c| own_of(&me, c, &key) != short(Y_PAGE)) { return format!("NOT REACHED the pin everywhere | {label} | FIRST {first}"); }
    if off { me.rig.m[d].engine.stop(false); }
    if !removed_everywhere(&me, e, &[b, e], &key) { return format!("NOT REACHED removal | {label}"); }
    let on_d = by_key(&me, d, &key)[0].clone();
    did &= if out { brought_back(&me, d, &on_d, 5) } else { group_named(&me.rig, d, &["Case", "Team"]).is_some_and(|group| full(&me.rig, d, Action::DropIntoGroup { group, tabs: vec![on_d.clone()] })) };
    let local = own_of(&me, d, &key);
    if off { let _ = me.rig.m[d].engine.enter_phrase(&pstr(me.rig.folder.path()), &me.rig.m[e].words()); }
    let mut trace = Vec::new();
    did &= in_order(&me, d, b, e, order, 0, &key, &mut trace);
    me.turns(8, &[d, b, e]);
    homes_ending(me, &[d, b, e], b, &key, &[short(Y_PAGE)], None, did, true, label, format!("FIRST {first} | LOCAL AFTER THE MOVE {local} | TRACE {}", trace.join("; ")))
}

const ROLL: [(usize, usize); 3] = [(0, 1), (1, 2), (2, 0)];

#[test]
fn homes_order_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in ROLL { for off in [false, true] { for s in 0..3 { for open in [false, true] { for h in 0..6 { for o in 0..7 { if h != 4 || s == 2 { ways.push((k, d, e, off, s, open, h, o, 0)); } } } } } } } }
    show_rows("homes", ways.par_iter().map(|w| std::panic::catch_unwind(|| homes_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn homes_between_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in ROLL { for off in [false, true] { for s in 0..3 { for h in [0, 1, 4] { for o in 3..7 { for w in 1..8 { if h != 4 || s == 2 { ways.push((k, d, e, off, s, true, h, o, w)); } } } } } } } }
    show_rows("homesbetween", ways.par_iter().map(|w| std::panic::catch_unwind(|| homes_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn homes_special_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in ROLL { for off in [false, true] { for s in 0..3 { for c in 0..6 { for o in [0, 1, 2, 3, 4, 6] { if c != 0 || o == 0 { ways.push((k, d, e, off, s, c, o)); } } } } } } }
    show_rows("homesspecial", ways.par_iter().map(|w| std::panic::catch_unwind(|| special_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn homes_known_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in roles() { for g in [false, true] { for off in [false, true] { for o in [0, 1, 2, 3, 4, 6] { for out in [false, true] { ways.push((k, d, e, g, off, o, out)); } } } } } }
    show_rows("homesknown", ways.par_iter().map(|w| std::panic::catch_unwind(|| known_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn homes_mixed_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in ROLL { for off in [false, true] { for (s, h) in [(1, 0), (2, 0), (2, 4)] { for old in 1..5 { for o in 0..7 { ways.push(((k, d, e, off, s, true, h, o, 0), old)); } if h == 0 { for o in [3, 5] { for w in [1, 5] { ways.push(((k, d, e, off, s, true, h, o, w), old)); } } } } } } } }
    show_rows("homesmixed", ways.par_iter().map(|w| std::panic::catch_unwind(|| homes_with(w.0, w.1)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

const COMES_AGAIN: [&str; 8] = ["a new address set while away, a third one away with the old one", "a new address known to two, a third one missed it and brings the pin back too", "two away set different addresses", "really removed, the one away comes back without a change", "really removed again after it came back", "really removed again while the one that brought it back is away", "comes back as a loose pin", "a new address known to two, the third one missed it and only it brings the pin back"];
const AGAIN_ORDER: [&str; 4] = ["the first one syncs twice, then the third one", "the third one syncs twice, then the first one", "all in turn", "each once, the remover twice"];

fn again_row(way: (usize, usize, usize, bool, usize, usize, bool)) -> String {
    let (kind, d, e, off, case, order, other) = way;
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} removes, {} brings it back, {} is the third | {} | {} | {} | {}", OWN[kind], n[e], n[d], n[b], if off { "sync off and on" } else { "only offline" }, COMES_AGAIN[case], AGAIN_ORDER[order], if other { "both show another page" } else { "both show the own page" });
    let (mut me, on_d, key) = match homes_start(kind, d, b, 0, true) { Ok(x) => x, Err(e) => return format!("{e} | {label}") };
    let on_b = by_key(&me, b, &key)[0].clone();
    let mut did = true;
    let words = me.rig.m[e].words();
    let leaves = |me: &Shared, c: usize| if off { me.rig.m[c].engine.stop(false); };
    let joins = |me: &Shared, c: usize| if off { let _ = me.rig.m[c].engine.enter_phrase(&pstr(me.rig.folder.path()), &words); };
    let sets = |me: &Shared, c: usize, t: &TabId, page: &str| full(&me.rig, c, Action::UpdatePage { tab: t.clone(), update: page_to(page) }) && full(&me.rig, c, Action::SetPinnedUrl { tab: t.clone(), url: Some(page.into()) }) && (other || full(&me.rig, c, Action::UpdatePage { tab: t.clone(), update: page_to(page) }));
    let third_away = matches!(case, 0 | 1 | 2 | 7);
    if third_away { leaves(&me, b); }
    if matches!(case, 1 | 7) {
        did &= sets(&me, d, &on_d, CHOSEN[0]);
        me.turns(4, &[d, e]);
        if own_of(&me, e, &key) != short(CHOSEN[0]) { return format!("NOT REACHED the new address {} | {label}", owns(&me, &key)); }
    }
    if matches!(case, 4 | 5) {
        leaves(&me, d);
        if !removed_everywhere(&me, e, &[b, e], &key) { return format!("NOT REACHED first removal | {label}"); }
        if other { did &= me.go(d, &on_d, OTHER_OWN, false); }
        did &= brought_back(&me, d, &on_d, 0);
        joins(&me, d);
        me.turns(8, &[d, b, e]);
        if (0..3).any(|c| own_of(&me, c, &key) == "no pin") { return format!("NOT REACHED it came back {} | {label}", owns(&me, &key)); }
    }
    let first_away = !matches!(case, 4 | 7);
    if first_away { leaves(&me, d); }
    let there: Vec<usize> = (0..3).filter(|c| !(third_away && *c == b) && !(first_away && *c == d)).collect();
    if !removed_everywhere(&me, e, &there, &key) { return format!("NOT REACHED removal | {label}"); }
    let mut want: Vec<String> = vec!["OWN".into()];
    match case {
        0 => { did &= sets(&me, d, &on_d, CHOSEN[0]); want = vec![short(CHOSEN[0])]; }
        1 | 7 => want = vec![short(CHOSEN[0])],
        2 => { did &= sets(&me, d, &on_d, CHOSEN[0]) && sets(&me, b, &on_b, CHOSEN[1]); want = vec![short(CHOSEN[0]), short(CHOSEN[1])]; }
        _ => {}
    }
    if other && matches!(case, 0 | 1 | 2 | 6) { did &= me.go(d, &on_d, OTHER_OWN, false); }
    if third_away && (other || case != 2) { did &= me.go(b, &on_b, FURTHER[0], false); }
    if matches!(case, 0 | 1 | 2) { did &= brought_back(&me, d, &on_d, 0) && brought_back(&me, b, &on_b, 2); }
    if case == 7 { did &= brought_back(&me, b, &on_b, 2); }
    if case == 6 { did &= full(&me.rig, d, Action::DropPinnedRows { tabs: vec![on_d.clone()], before: None }); }
    if first_away { joins(&me, d); }
    if third_away { joins(&me, b); }
    let mut trace = Vec::new();
    let rounds: Vec<usize> = match order { 0 => vec![d, d, b, b, e], 1 => vec![b, b, d, d, e], 2 => vec![d, b, e, d, b, e], _ => vec![d, b, e, e] };
    for c in rounds { step(&me, c, &key, &mut trace); }
    me.turns(8, &[d, b, e]);
    let files = |me: &Shared| -> std::collections::BTreeSet<_> { super::tests::folder_files(me.rig.folder.path()).into_iter().collect() };
    let records = |me: &Shared| (0..3).map(|c| format!("{}+{}", record_of(me, c, &format!("pin:t:{key}")), record_of(me, c, &format!("pgh:{key}")))).collect::<Vec<_>>().join("/");
    let (settled, known, was) = (owns(&me, &key), files(&me), records(&me));
    me.turns(10, &[d, b, e]);
    let calm = files(&me) == known && owns(&me, &key) == settled && records(&me) == was;
    let more = files(&me).difference(&known).count();
    for c in 0..3 { me.rig.restart(c); }
    me.turns(6, &[d, b, e]);
    let end = owns(&me, &key);
    let all: Vec<&str> = end.split('/').collect();
    let mut bad: Vec<&str> = Vec::new();
    let removed = matches!(case, 3 | 4 | 5);
    if removed {
        if all.iter().any(|h| *h != "no pin") { bad.push("THE REMOVED PIN IS BACK"); }
        if !records(&me).split('/').all(|r| r == "removed+removed" || r == "none+none") { bad.push("A RECORD OF THE REMOVED PIN IS THERE"); }
    } else if all.iter().all(|h| *h == "no pin") { bad.push("PIN GONE"); } else {
        if all.iter().any(|h| *h == "no pin" || h.ends_with("pins")) { bad.push("PIN NOT ONCE EVERYWHERE"); } else if all.iter().any(|h| !want.iter().any(|w| w == h)) { bad.push("OWN ADDRESS WRONG"); }
        if all.windows(2).any(|x| x[0] != x[1]) { bad.push("COMPUTERS DIFFER"); }
    }
    if !calm { bad.push("NOT AT REST"); }
    if end != settled { bad.push("OTHER AFTER A RESTART"); }
    let verdict = if !did { "NOT REACHED step".to_owned() } else if bad.is_empty() { "right".to_owned() } else { bad.join(" + ") };
    format!("{verdict} | {label} | WANT {} | SETTLED {settled} | END {end} | RECORDS {} | NEW FILES {more} | TRACE {}", if removed { "removed".into() } else { want.join(" or ") }, records(&me), trace.join("; "))
}

#[test]
fn homes_again_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in ROLL { for off in [false, true] { for c in 0..8 { for o in 0..4 { for x in [false, true] { ways.push((k, d, e, off, c, o, x)); } } } } } }
    show_rows("homesagain", ways.par_iter().map(|w| std::panic::catch_unwind(|| again_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

#[test]
fn homes_folder_trace_table() {
    FOLDERS_TOO.with(|f| f.set(true));
    show_rows("homesfolder", [1, 2].iter().map(|shows| { println!("CASE homesstep 00 ROW {shows}"); special_row((1, 2, 0, false, *shows, 1, 6)) }).collect());
}

const PIN_MOVES: [&str; 20] = ["dragged from a folder into another one", "dragged from a folder into a nested one of another", "dragged from a nested folder into the one around it", "dragged from a nested folder into another one", "dragged onto a pin in another folder, which makes a new one", "New Group with the shortcut, straight from the folder", "dragged out of the folder to the loose pins", "dragged from the loose pins into a folder", "dragged from a folder to the Top Apps", "dragged from the Top Apps into a folder", "from the Top Apps to the loose pins", "from the loose pins to the Top Apps", "menu, Group, from a folder into another one", "menu, Group, from the loose pins into a folder", "command bar, Pin to a folder, from another folder", "Unpin, then Pin Tab", "SetPin as a row on a pin in a folder", "SetPin as a row on a loose pin", "dragged out of a folder to the loose pins and back in", "dragged within its folder"];

fn dragged_into(me: &Shared, c: usize, tab: &TabId, target: &ardia_state::GroupId) -> bool {
    let s = me.rig.m[c].store.snapshot();
    let act = |action: Action| me.rig.m[c].store.dispatch(action).is_ok();
    let now = s.group_of(tab.as_str()).map(|g| g.id.clone());
    let window = s.tabs[tab].window_id.clone();
    if now.as_ref() == Some(target) { return act(Action::MoveTab { tab: tab.clone(), window, index: 0 }); }
    if now.is_some() && !act(Action::RemoveFromGroups { tabs: vec![tab.clone()] }) { return false; }
    let first = s.groups[target].tab_ids.first().cloned();
    let index = { let s = me.rig.m[c].store.snapshot(); let order: Vec<TabId> = s.windows[&window].tab_ids.iter().filter(|t| *t != tab).cloned().collect(); first.and_then(|f| order.iter().position(|t| *t == f)).unwrap_or(order.len()) };
    act(Action::MoveTab { tab: tab.clone(), window, index }) && act(Action::DropIntoGroup { group: target.clone(), tabs: vec![tab.clone()] })
}

fn moved_row(way: (usize, usize, usize, bool)) -> String {
    let (kind, how, shows, loaded) = way;
    let label = format!("{} | {} | {} | {}", OWN[kind], PIN_MOVES[how], ["shows its own page", "shows another page"][shows], if loaded { "loaded" } else { "asleep" });
    let me = match dup_start(kind, false) { Ok(me) => me, Err(e) => return format!("{e} | {label}") };
    if !me.rig.pin(0, OTHER_PIN, "row") { return format!("NOT REACHED the other pin | {label}"); }
    me.turns(6, &[2, 1, 0]);
    let Some(tab) = me.rig.find(0, SPOTS[3]) else { return format!("NOT REACHED pin | {label}") };
    let key = me.rig.m[0].store.snapshot().tabs[&tab].pin_key().to_owned();
    let act = |action: Action| me.rig.m[0].store.dispatch(action).is_ok();
    let named = |names: &[&str]| group_named(&me.rig, 0, names);
    let (Some(shelf), Some(case)) = (named(&["Shelf"]), named(&["Case", "Team"])) else { return format!("NOT REACHED folders | {label}") };
    let mut ready = act(Action::DropIntoGroup { group: shelf.clone(), tabs: vec![tab.clone()] });
    let nests = matches!(how, 1 | 2 | 3);
    let mut inner = None;
    if nests {
        if how == 1 { ready &= me.rig.find(0, OTHER_PIN).is_some_and(|mate| act(Action::DropIntoGroup { group: case.clone(), tabs: vec![mate.clone()] }) && act(Action::CreateGroup { tabs: vec![mate], name: "Inner".into() })); } else { ready &= act(Action::DropIntoGroup { group: case.clone(), tabs: vec![tab.clone()] }) && act(Action::CreateGroup { tabs: vec![tab.clone()], name: "Inner".into() }); }
        inner = named(&["Inner"]);
        ready &= inner.is_some();
    }
    let row = |pin: TabPin| act(Action::PinTabs { tabs: vec![tab.clone()], pin: Some(pin) });
    if matches!(how, 7 | 11 | 13 | 17) { ready &= row(TabPin::Row); }
    if matches!(how, 9 | 10) { ready &= row(TabPin::TILE); }
    if own_of(&me, 0, &key) != "OWN" { return format!("NOT REACHED own address {} | {label}", own_of(&me, 0, &key)); }
    if shows == 1 { ready &= me.go(0, &tab, OTHER_OWN, false); }
    me.page(0, &tab, loaded);
    let before = own_of(&me, 0, &key);
    let did = match how {
        0 => dragged_into(&me, 0, &tab, &case),
        1 | 3 => { let to = if how == 1 { inner.clone().unwrap_or(case.clone()) } else { shelf.clone() }; dragged_into(&me, 0, &tab, &to) }
        2 => dragged_into(&me, 0, &tab, &case),
        4 => { let mate = me.rig.m[0].store.snapshot().groups[&case].tab_ids.first().cloned(); mate.is_some_and(|mate| dragged_into(&me, 0, &tab, &case) && act(Action::CreateGroup { tabs: vec![mate, tab.clone()], name: String::new() })) }
        5 => act(Action::GroupTabs { tabs: vec![tab.clone()], name: String::new(), pinned: true }),
        6 => act(Action::DropPinnedRows { tabs: vec![tab.clone()], before: None }),
        7 | 9 => dragged_into(&me, 0, &tab, &case),
        8 | 11 => row(TabPin::TILE),
        10 => row(TabPin::Row),
        12 | 13 => act(Action::AddToGroup { group: case.clone(), tabs: vec![tab.clone()] }),
        14 => act(Action::DropIntoGroup { group: case.clone(), tabs: vec![tab.clone()] }),
        15 => act(Action::RemoveFromGroups { tabs: vec![tab.clone()] }) && act(Action::SetPin { tab: tab.clone(), pin: Some(TabPin::Row) }),
        16 | 17 => act(Action::SetPin { tab: tab.clone(), pin: Some(TabPin::Row) }),
        18 => act(Action::DropPinnedRows { tabs: vec![tab.clone()], before: None }) && dragged_into(&me, 0, &tab, &case),
        _ => dragged_into(&me, 0, &tab, &shelf),
    };
    let after = own_of(&me, 0, &key);
    let place = { let s = me.rig.m[0].store.snapshot(); s.tabs.get(&tab).map_or("gone".to_owned(), |t| s.group_of(tab.as_str()).map_or(format!("{:?}", t.pin), |g| format!("in {}", g.name))) };
    me.turns(6, &[2, 1, 0]);
    let synced = owns(&me, &key);
    let verdict = if !ready { "NOT REACHED ready" } else if !did { "NOT REACHED move" } else if after == before { "keeps its address" } else { "LOSES ITS ADDRESS" };
    format!("{verdict} | {label} | BEFORE {before} | AFTER {after}, {place} | AFTER A SYNC {synced}")
}

#[test]
fn moved_homes_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for h in 0..20 { for s in 0..2 { for l in [false, true] { ways.push((k, h, s, l)); } } } }
    show_rows("moved", ways.par_iter().map(|w| std::panic::catch_unwind(|| moved_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

type Files = std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>;

const OFFLINE_CYCLES: [usize; 3] = [0, 1, 3];
const CONNECTS: [&str; 5] = ["its files arrive first and the watcher syncs twice before it answers", "it gets the others' files first and syncs once, then its files arrive", "both ways at once, it syncs first", "both ways at once, everybody in turn", "both ways at once, but its answer arrives only after the watcher's second sync"];

fn files_in(me: &Shared) -> Files { super::tests::folder_files(me.rig.folder.path()).into_iter().filter_map(|p| std::fs::read(&p).ok().map(|bytes| (p, bytes))).collect() }

fn put_files(me: &Shared, files: &Files) {
    let now = files_in(me);
    for path in now.keys().filter(|p| !files.contains_key(*p)) { let _ = std::fs::remove_file(path); }
    for (path, bytes) in files.iter().filter(|(p, b)| now.get(*p) != Some(*b)) {
        if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
        std::fs::write(path, bytes).unwrap();
    }
}

fn both_files(base: &Files, one: &Files, two: &Files) -> Files {
    let mut all = one.clone();
    for (path, bytes) in two { if all.get(path).is_none_or(|was| base.get(path) == Some(was)) { all.insert(path.clone(), bytes.clone()); } }
    all
}

fn step_apart(me: &Shared, c: usize, view: &mut Files, key: &str, trace: &mut Vec<String>) {
    let others = files_in(me);
    put_files(me, view);
    step(me, c, key, trace);
    *view = files_in(me);
    put_files(me, &others);
}

fn offline_row(way: (usize, usize, usize, usize, usize, usize, usize)) -> String {
    let (kind, d, e, shows, how, cycles, connect) = way;
    let b = 3 - d - e;
    let n = ["A", "B", "C"];
    let label = format!("{} | {} removes, {} was offline, {} watches | {} | {} | {} syncs of its own while offline | {}", OWN[kind], n[e], n[d], n[b], HOME_SHOWS[shows], BACK_TO[how], OFFLINE_CYCLES[cycles], CONNECTS[connect]);
    let (me, on_d, key) = match homes_start(kind, d, b, shows, true) { Ok(x) => x, Err(e) => return format!("{e} | {label}") };
    let base = files_in(&me);
    let mut view = base.clone();
    if !removed_everywhere(&me, e, &[b, e], &key) { return format!("NOT REACHED removal | {label}"); }
    let mut did = true;
    if shows == 2 { did &= me.go(d, &on_d, OTHER_OWN, false); }
    did &= brought_back(&me, d, &on_d, how);
    let local = own_of(&me, d, &key);
    let mut trace = Vec::new();
    for _ in 0..OFFLINE_CYCLES[cycles] { step_apart(&me, d, &mut view, &key, &mut trace); }
    let sent = view.iter().any(|(p, bytes)| base.get(p) != Some(bytes));
    trace.push(format!("CONNECTED, OWN FILES {sent}"));
    let others = files_in(&me);
    match connect {
        0 => { put_files(&me, &both_files(&base, &others, &view)); for c in [b, b, e, d] { step(&me, c, &key, &mut trace); } }
        1 => { view = both_files(&base, &view, &others); step_apart(&me, d, &mut view, &key, &mut trace); let now = files_in(&me); put_files(&me, &both_files(&base, &now, &view)); for c in [b, b, e, e, d] { step(&me, c, &key, &mut trace); } }
        2 => { put_files(&me, &both_files(&base, &others, &view)); for c in [d, b, b, e, d] { step(&me, c, &key, &mut trace); } }
        3 => { put_files(&me, &both_files(&base, &others, &view)); for c in [b, e, d, b, e, d] { step(&me, c, &key, &mut trace); } }
        _ => {
            put_files(&me, &both_files(&base, &others, &view));
            step(&me, b, &key, &mut trace);
            let was = files_in(&me);
            let mut view = was.clone();
            step_apart(&me, d, &mut view, &key, &mut trace);
            step(&me, b, &key, &mut trace);
            let now = files_in(&me);
            put_files(&me, &both_files(&was, &now, &view));
            for c in [e, d, b] { step(&me, c, &key, &mut trace); }
        }
    }
    me.turns(6, &[d, b, e]);
    homes_ending(me, &[d, b, e], b, &key, &["OWN".to_owned()], None, did, true, label, format!("LOCAL AFTER THE MOVE {local} | TRACE {}", trace.join("; ")))
}

#[test]
fn homes_offline_table() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for k in [0, 1, 3] { for (d, e) in ROLL { for (s, h) in [(2, 4), (2, 0), (1, 0), (0, 0)] { for y in 0..3 { for c in 0..5 { ways.push((k, d, e, s, h, y, c)); } } } } }
    show_rows("homesoffline", ways.par_iter().map(|w| std::panic::catch_unwind(|| offline_row(*w)).unwrap_or_else(|_| format!("PANIC | {w:?}"))).collect());
}

fn tabs_told(me: &Shared, when: &str, key: &str) {
    if !FOLDERS_TOO.with(|f| f.get()) { return; }
    for (n, name) in ["A", "B", "C"].iter().enumerate() {
        let s = me.rig.m[n].store.snapshot();
        let members = crate::adapters::pinned::pinned_members(&s);
        let mut out = String::new();
        for w in s.windows.values() {
            for t in w.tab_ids.iter().filter_map(|id| s.tabs.get(id)) {
                if t.pin_key() != key && !t.url.contains("p3.example") && !t.pin_home().contains("p3.example") { continue; }
                let folder = s.group_of(t.id.as_str()).map_or("-".to_owned(), |g| g.name.clone());
                out += &format!(" [{}{} own={:?} in {folder} {:?} <{} key {}>]", if members.contains(&t.id) || t.pin.is_some() { "PIN " } else { "" }, t.url, t.pinned_url, t.page.kind, t.id, t.pin_key());
            }
        }
        let inner = me.rig.m[n].engine.inner.lock();
        for scope in inner.scopes.values() {
            for k in [format!("pin:t:{key}"), format!("pgh:{key}")] {
                if let Some(b) = scope.base.get(&k) { out += &format!(" base {k}={b}"); }
            }
        }
        drop(inner);
        println!("TABS {when} {name}{out}");
    }
}
