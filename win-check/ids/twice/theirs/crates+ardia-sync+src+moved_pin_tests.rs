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
    format!("{verdict} | {} | {} | {many} windows | {} | {} | {} | {} | {} removes, {} brings it back, windows on {} | X LEFT {left:?} did {did} moved {moved} | START {start} | LINKED BEFORE {was} {before_link} | AFTER {after} | LINK {after_link} | 10 MORE {more} | RESTART {end} | LINK {end_link} | SHARES {shares}/{} | PINS {pins:?}", ["only A had X before", "old keys", "old keys, C changed a page", "A and B had X before"][kind], SHARING[mode], if asleep { "asleep" } else { "awake" }, if live == 0 { "used in the front window" } else { "used in the other window" }, ["sync off and on", "only offline"][route], ["loose row", "into Shelf", "Top App"][place], name(e), name(d), name(b), rig.m[b].store.snapshot().settings.share_tabs_across_windows)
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
