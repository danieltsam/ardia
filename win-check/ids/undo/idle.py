import pathlib
P=pathlib.Path; p=P("crates/ardia-sync/src/adapters/pinned/told_pages.rs"); s=p.read_text()
a="            match Told::look(told.get_mut(key), &here, &shared, now) {\n"; assert s.count(a)==1
s=s.replace(a,"            if key.starts_with(PIN_TAB) && here.1 != shared {\n                println!(\"TOLD here {:?} | shared {:?} | told {:?} | next {:?} | old {} | keeps {} | home_set {home_set} moved {moved}\", here, shared, told.get(key), Told::next(told.get(key), &here, &shared, now), may_be_old(key), keeps_its_page(&copy_id));\n            }\n"+a); p.write_text(s)
q=P("crates/ardia-sync/src/adapters/pinned/extract.rs"); t=q.read_text(); a="    let outgoing = super::told_pages::hold_told_pages(\n"; assert t.count(a)==1
t=t.replace(a,"    for (k, v) in values.iter().filter(|(k, _)| k.starts_with(PIN_TAB)) {\n        println!(\"EXTRACT pulled {} {k} mine {v} | base {:?} | remote {:?} | queued {}\", cx.has_pulled(), cx.base(k), cx.remote(k), cx.queued(k));\n    }\n"+a); q.write_text(t)
r=P("crates/ardia-sync/src/idle_pages_tests.rs"); u=r.read_text(); i=u.index("fn a_page_opened_in_one_window_goes_out_though_another_window_sent_it_before()"); j=u.index("\n}\n",i); w=u[i:j]
a="    for _ in 0..3 {\n        round(&macs);\n    }\n    assert_eq!(there(&macs[1]).0, page(\"first\"));"; assert w.count(a)==1
w=w.replace(a,"    println!(\"IDLE start\");\n    for n in 0..5 {\n        for (i, mac) in macs.iter().enumerate() {\n            println!(\"IDLE round {n} mac {i} cycles\");\n            mac.cycles(1);\n            println!(\"IDLE round {n} after {i}: {:?}\", macs.iter().map(there).collect::<Vec<_>>());\n        }\n    }\n    assert_eq!(there(&macs[1]).0, page(\"first\"));"); r.write_text(u[:i]+w+u[j:])
