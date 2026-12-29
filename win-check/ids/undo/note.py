import pathlib
p=pathlib.Path("crates/ardia-sync/src/adapters/pinned/told_pages.rs"); s=p.read_text()
i=s.index("pub(super) fn forget_pages_sync_wrote("); j=s.index("\n}\n",i); t=s[i:j]
a="        told.retain(|key, _| before.get(key) == after.get(key));\n"; assert t.count(a)==1
t=t.replace(a,a+"        for (key, page) in after.iter().filter(|(key, _)| !before.contains_key(*key)) {\n            told.insert(key.clone(), Told::after(None, page.clone(), None));\n        }\n")
p.write_text(s[:i]+t+s[j:])
