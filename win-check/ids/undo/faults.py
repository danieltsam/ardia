import subprocess, sys
B = "crates/ardia-sync/src/adapters/pinned/"
C = [('a page never waits', 'extract.rs', '!cx.has_pulled() || has_news(cx, k)', '{ let _ = (k, has_news); false }'), ("a page waits for somebody's page", 'extract.rs', '["g", "pos", "t", "i"]', '["g", "pos", "t", "i", "u", "ti"]'), ('a page is only decided before reading', '../../../../ardia-sync-merge/src/scope.rs', 'state.runtime.has_pulled = true;', 'state.runtime.has_pulled = false;'), ("it's decided before reading from the second sync on", '../../../../ardia-sync-merge/src/scope.rs', '    state.runtime.has_pulled = false;\n', ''), ('a new own address waits', 'told_pages.rs', 'Next::Goes if !home_set && keeps_its_page', 'Next::Goes if keeps_its_page'), ('only a loaded tab waits', 'told_pages.rs', '!t.page.is_asleep() ||', 't.page.has_page() ||'), ('a sleeping tab waits', 'told_pages.rs', '!t.page.is_asleep() ||', 'true ||')]
bad = [n for n, f, a, b in C if open(B + f).read().count(a) != 1]
if bad or "--list" in sys.argv:
    print(bad or f"{len(C)} patterns match"); sys.exit(bool(bad))
for n, f, a, b in C:
    s = open(B + f).read(); open(B + f, "w").write(s.replace(a, b))
    r = subprocess.run(["cargo", "test", "-p", "ardia-sync", "--lib", "--", "--test-threads=8"], capture_output=True, text=True); open(B + f, "w").write(s)
    hit = [x.split()[1].split("::")[-1] for x in r.stdout.splitlines() if x.startswith("test ") and x.endswith("FAILED")]
    print(("CAUGHT  " if hit else "MISSED  " if "running " in r.stdout else "NOBUILD ") + n, hit[:3], flush=True)
    if not hit:
        bad.append(n); print("\n".join(x for x in r.stderr.splitlines() if x.startswith("error"))[:300])
sys.exit(bool(bad))
