
fn told(m: &Mac) -> String {
    let s = m.store.snapshot();
    let members = pinned_group_members(&s.groups);
    let mut out: Vec<String> = s.tabs.values().filter(|t| t.url != OTHER && t.url != DOCS).map(|t| {
        let page = t.url.trim_start_matches("https://").trim_end_matches(".example/");
        format!("{page}{}{} key {}", if t.pin.is_some() || members.contains(&t.id) { " PIN" } else { "" }, if t.page.is_asleep() { " asleep" } else { "" }, t.pin_key())
    }).collect();
    out.sort();
    let inner = m.engine.inner.lock();
    let mut open: Vec<String> = inner.scopes.values().flat_map(|st| st.records.iter().filter(|(k, _)| (k.starts_with("tab") || k.starts_with("ot") || k.contains(":t:")) && !k.contains("pinn")).map(|(k, r)| format!("{k}={}", r.v.get("u").and_then(Value::as_str).unwrap_or("-").trim_start_matches("https://"))).collect::<Vec<_>>()).collect();
    open.sort();
    format!("{out:?}\nTRACE        records {open:?}")
}

#[test]
fn trace_twice() {
    for both_had_it in [false, true] {
        let (macs, folder) = three_that_share_tabs(both_had_it);
        let path = pstr(folder.path());
        for (name, page) in [("New", CHANGED), ("Newer", NEWS)] {
            println!("TRACE ===== both {both_had_it} round {name}");
            remove_and_bring_back(&macs, &path, name, |left| {
                for m in &macs { println!("TRACE   removed   {} {}", m.name, told(m)); }
                go_on(&macs[1], &left, page, false);
                println!("TRACE   gone on   {} {}", macs[1].name, told(&macs[1]));
                macs[1].cycles(1);
                println!("TRACE   synced    {} {}", macs[1].name, told(&macs[1]));
                settle(&[&macs[1], &macs[2]]);
                println!("TRACE   settled   {} {}", macs[1].name, told(&macs[1]));
            });
            for m in &macs { println!("TRACE   back      {} {}", m.name, told(m)); }
        }
    }
}
