"""What a killed mux had sent is named by the next one (T-1383): a command runs, the process of the home is killed,
and a drain of its machine gives 79 with the command's id. A machine with nothing out gives 0, and the files with the
ids hold nobody up: the home works again, also where another program has one of them open."""
import glob
import json
import os
import time

from home import Home
from lab import main, until


def ids(answer):
    return sorted(str(row.get("id")) for row in answer.get("remaining", []))


def body(home, report):
    home.add("m1")
    home.add("m2")
    home.ask_json("start", "--all")
    report.check(bool(home.all_up()), "two machines are up")
    ran = home.dir + "/ran"
    asks = [home.popen(home.exec_args("echo %s >> %s; sleep 25" % (name, ran), "m1", "%s/%s.json" % (home.dir, name),
                                      ("--id", name))) for name in ("one", "two")]
    until(lambda: os.path.exists(ran) and len(open(ran).read().split()) == 2, 15)
    files = glob.glob(home.home + "/**/*.ids", recursive=True)
    report.check(len(files) > 0, "the ids stand in files", "%d" % len(files))
    held = [open(name, "rb") for name in files]  # as a virus scanner has them
    home.end(home.pid_of_all())
    for p in asks:
        p.communicate(timeout=60)
    results = [json.load(open("%s/%s.json" % (home.dir, name), encoding="utf-8")) for name in ("one", "two")]
    report.check([r["sent"] for r in results] == [True, True] and all(r["kind"] == "unknown" for r in results),
                 "both callers hear that the outcome is unknown", repr(results))
    up = until(lambda: home.machine("m1").get("state") == "up" and home.machine("m2").get("state") == "up", 40, 0.2)
    report.check(bool(up), "the home is back by itself", repr(home.state())[:300])
    code, answer, secs = home.ask_json("stop", "m2", "--drain", "0")
    report.check(code == 0 and not ids(answer), "a machine with nothing out drains with 0", "%s %r" % (code, answer))
    code, answer, secs = home.ask_json("stop", "m1", "--drain", "0")
    report.check(code == 79 and ids(answer) == ["one", "two"],
                 "a drain after the kill gives 79 and names both", "%s %.1f s %r" % (code, secs, answer))
    for f in held:
        f.close()
    home.ask_json("start", "--all")
    run = None
    if until(lambda: home.machine("m1").get("state") == "up", 40, 0.2):
        run = home.on("m1", "echo again")
    report.check(run is not None and run.rc == 0 and run.out.split() == [b"again"], "the machine takes commands again", repr(run))
    time.sleep(1)
    report.check(len(open(ran).read().split()) == 2, "no command ran a second time", open(ran).read())


if __name__ == "__main__":
    main("t22_pending", body, 200, Home)
