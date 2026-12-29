import subprocess, sys
B = "crates/ardia-sync/src/adapters/pinned/"
C = [("the address isn't sent again", 'small.rs', 'republishing(move |k| sent_again.contains(k))', 'republishing(move |k| sent_again.contains(k) && false)'), ("it's also sent for a pin that stays removed", 'homes.rs', 'is_there(PIN_TAB) == Some(true) && ', ''), ("it's sent though it isn't removed", 'homes.rs', 'is_there(PIN_HOME) == Some(false)', 'is_there(PIN_HOME).is_some()')]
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
