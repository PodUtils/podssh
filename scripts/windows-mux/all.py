"""All tests of the mux on this Windows, one after another: python all.py PODSSH.EXE [t1 t5 ...]

One line for each check, and at the end one for each test; the exit code is 0 when each passed. A
file passes the gate of Windows when it starts and all of these pass on a real Windows. The two
users of t2 and the desktop of t3 need more than one session: see the heads of those files."""
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
TESTS = ("t1_starts", "t3_windows", "t4_life", "t5_bytes", "t6_breaks", "t7_replace", "t8_numbers",
         "t9_streams", "t10_tunnels", "t11_callers",
         "t12_session", "t13_states", "t17_rates", "t18_both", "t19_begin")
# One process for all machines of a home: only in a program that has `mux add`.
HOME = ("t14_home", "t15_change", "t16_many", "t20_ended", "t22_pending")
# They need a carrier of their own: JUMP_TEST, as their heads say.
JUMP = ("t21_jump", "t25_agent") if os.environ.get("JUMP_TEST") else ()
LIMIT = 1300


def main():
    if len(sys.argv) < 2 or not os.path.isfile(sys.argv[1]):
        raise SystemExit("usage: python all.py PODSSH.EXE [t1 t5 ...]")
    exe = os.path.abspath(sys.argv[1])
    version = subprocess.run([exe, "--version"], capture_output=True, text=True, timeout=60)
    print("%s starts: rc %d, %s" % ("PASS" if version.returncode == 0 else "FAIL", version.returncode,
                                   version.stdout.strip()), flush=True)
    if version.returncode != 0:
        return 1
    has_homes = subprocess.run([exe, "mux", "--help"], capture_output=True, text=True, timeout=60).stdout.count("mux add") > 0
    if not has_homes:
        print("NOTE this program has no home of machines: %s left out" % ", ".join(HOME), flush=True)
    ends = []
    for name in TESTS + (HOME + JUMP if has_homes else ()):
        if sys.argv[2:] and name.split("_")[0] not in sys.argv[2:]:
            continue
        begun = time.time()
        try:
            code = subprocess.run([sys.executable, "-u", "%s/%s.py" % (HERE, name), exe], timeout=LIMIT).returncode
        except subprocess.TimeoutExpired:
            code = "no end within %d s" % LIMIT
        ends.append((name, code, time.time() - begun))
    print()
    for name, code, secs in ends:
        print("%s %s (%.0f s)" % ("PASS" if code == 0 else "FAIL", name, secs))
    return 0 if all(code == 0 for _, code, _ in ends) else 1


raise SystemExit(main())
