#!/usr/bin/env python3
"""Exercise one reverse node from a separate client network namespace."""
import argparse
import concurrent.futures
import json
from pathlib import Path
import re
import secrets
import math
import os
import signal
import socket
import subprocess as sp
import threading
import time

CLOCK = time.monotonic
HOSTS = dict(pair="tcp.ssh.relay.ajam.dev", derp="tc301a.ipn.dev",
             transit="relay.mw.leastauthority.com")
SH = "/usr/bin/sh"
# A node may still be in a 20 s connect, then wait up to 45 s, when its road returns.
RETURN_LOGIN = 90
P = "/podssh"
NODE_SETUP = """
set -eu
mkdir -p /run/sshd /var/empty
grep -q '^sshd:' /etc/passwd || echo 'sshd:x:122:65534::/run/sshd:/usr/sbin/nologin' >> /etc/passwd
sed -i 's#^root:.*#root:x:0:0:root:/root:/usr/bin/sh#' /etc/passwd
ssh-keygen -q -t ed25519 -N '' -C rig -f /hk
printf '%s\\n' 'Port 2222' 'ListenAddress 127.0.0.1' 'HostKey /hk' 'AuthorizedKeysFile /allow' 'StrictModes no' 'UsePAM no' 'PermitRootLogin yes' 'PasswordAuthentication no' 'Subsystem sftp internal-sftp' >/config
/usr/sbin/sshd -f /config -E /sshd.log
"""
# Verify the peer certificate on a fresh connection to every pinned address.
DIAL = """
import socket, ssl, sys
host, ip = sys.argv[1:]
try:
    with socket.create_connection((ip,443), timeout=4) as s:
        with ssl.create_default_context().wrap_socket(s, server_hostname=host):
            pass
except TimeoutError:
    sys.exit(4)
"""
# The node's lines carry no time of their own; uptime is the rig's monotonic clock.
STAMP = """{ "$@" 2>&1; echo $? > /node.exit; } | while IFS= read -r line; do
    read -r up idle < /proc/uptime; printf '%s %s\\n' "$up" "$line"; done > /node.log"""


def run(argv, data=None, timeout=90):
    return sp.run(argv, input=data or b'', capture_output=True, timeout=timeout)


def cut_secrets(text):
    # A ticket, key or token is a long unbroken run: keep 8 characters of it.
    return re.sub(r'[A-Za-z0-9+/_=-]{24,}', lambda m: m[0][:8]+'...', text)


class Rig:
    def __init__(self, a):
        self.a = a
        self.name = 'ways-' + secrets.token_hex(6)
        self.node, self.client = [self.name + x for x in ('-n', '-c')]
        self.t = CLOCK()
        self.rows, self.lines, self.cuts = [], [], []
        self.boxes, self.ips = [], {}
        self.pair = False
        self.pool = concurrent.futures.ThreadPoolExecutor(6)
        self.jobs = []
        self.info = dict(case=a.case, mode=a.mode, bytes=a.size, lines=a.lines,
                         schedule=a.times, roads=a.roads, fault=a.fault,
                         processors=os.cpu_count(), load_start=os.getloadavg())
        self.log = a.output.with_suffix('.log').open('x')

    def record(self, check, passed, **values):
        row = dict(s=round(CLOCK()-self.t, 3), check=check, passed=bool(passed), **values)
        self.rows.append(row)
        print(json.dumps(row), flush=True)
        print(json.dumps(row), file=self.log, flush=True)

    def execute(self, box, *args, data=None, timeout=90):
        return run(['docker', 'exec', '-i', box, *args], data, timeout)

    def need(self, label, result):
        if result.returncode:
            raise RuntimeError(f'{label} exited {result.returncode}')
        return result.stdout

    def setup(self):
        a = self.a
        # The host's programs are mounted over the image, so any glibc image serves.
        image = a.image
        for name in ('rust', 'debian', 'ubuntu'):
            found = self.need('local image lookup', run(['docker', 'image', 'ls', '-q', name])).split()
            image = image or (found[0].decode() if found else None)
        if not image:
            raise RuntimeError('no local rust, debian or ubuntu image; pull one or pass --image')
        for box in (self.node, self.client):
            cmd = ['docker', 'run', '-d', '--pull', 'never', '--privileged', '--name', box]
            for path in ('/usr', '/lib', '/lib64', '/etc/alternatives', '/etc/ssl'):
                cmd += ['-v', f'{path}:{path}:ro']
            # A file under a read-only bind cannot be created as a mount point.
            cmd += ['-v', f'{a.binary}:/podssh:ro']
            for setting in ('PODSSH_CACHE_DIR=/cache', 'PODSSH_LAST_RESORT=no',
                            'PODSSH_RELAY='+HOSTS['pair'], 'PODSSH_DERP_SERVER='+HOSTS['derp'],
                            'PODSSH_TRANSIT=wss://'+HOSTS['transit'], 'PODSSH_DERP_MAIN=no',
                            'PODSSH_PIPING=no', 'PODSSH_TIMEOUT=2400s', 'HOME=/root', 'USER=root', 'PATH=/usr/sbin:/usr/bin:/'):
                if box == self.client and setting.startswith("PODSSH_RELAY="):
                    continue
                cmd += ['-e', setting]
            self.need('container start', run(cmd + ['--entrypoint', '/usr/bin/sleep', image, 'infinity']))
            self.boxes.append(box)
            self.need('stock SSH shell', self.execute(box, SH, '-ec',
                      'if [ ! -x /bin/sh ] || ! /bin/sh -c true; then ln -sfn /usr/bin/sh /bin/sh; fi'))
            self.need('cache setup', self.execute(box, 'mkdir', '-m700', '/cache'))
        self.info['version'] = self.need('version', self.execute(self.node, P, '--version')).decode().strip()
        for road, host in HOSTS.items():
            self.ips[road] = sorted({r[4][0] for r in socket.getaddrinfo(host, 443, type=socket.SOCK_STREAM)})
        if len(set(sum(self.ips.values(), []))) != sum(map(len, self.ips.values())):
            raise RuntimeError('road addresses overlap')
        hosts = ''.join(f'{ip} {HOSTS[r]}\n' for r, ips in self.ips.items() for ip in ips)
        for box in self.boxes:
            self.need('pin hosts', self.execute(box, SH, '-c', 'cat >> /etc/hosts', data=hosts.encode()))
        self.need('sshd setup', self.execute(self.node, SH, '-c', NODE_SETUP))
        self.need('client identity', self.execute(self.client, 'ssh-keygen', '-q', '-t', 'ed25519',
                                                 '-N', '', '-C', 'rig', '-f', '/id'))
        self.need('channel key', self.execute(self.client, SH, '-ec', '''
            umask 077
            openssl genpkey -algorithm ed25519 -out /identity
            openssl pkey -in /identity -outform DER -out /seed.der
            openssl pkey -in /identity -pubout -outform DER -out /pub.der
            tail -c32 /seed.der | od -An -tx1 | tr -d ' \\n' > /noise
            tail -c32 /pub.der | od -An -tx1 | tr -d ' \\n' > /public
        '''))
        self.transfer(self.client, '/public', self.node, '/door')
        self.transfer(self.client, '/id.pub', self.node, '/allow')
        self.transfer(self.node, '/hk.pub', self.client, '/hk.pub')
        self.need('pair create', self.execute(self.node, P, 'relay', 'pair', self.name,
                                              '--operator-file', '/op'))
        self.pair = True
        self.transfer(self.node, '/op', self.client, '/op')
        flags = ['--iroh'] if a.case == 'iroh' else ['--derp', '--derp-server', HOSTS['derp']]
        args = [P, 'node', self.name, '127.0.0.1:2222', '--allow', '/door',
                '--resume-deadline', '30m', *flags]
        self.need('node start', self.execute(self.node, SH, '-c',
                  '( '+STAMP+' ) </dev/null >/dev/null 2>&1 &', 'sh', *args))
        for _ in range(75):
            output = self.execute(self.node, 'cat', '/node.log').stdout
            ticket = re.search(rb'\bticket (derp:\S+)', output)
            if ticket and a.case != 'iroh':
                self.put(self.client, '/cache/derp-'+self.name+'.ticket', ticket[1]+b'\n')
                break
            if a.case == 'iroh' and b'iroh:' in output:
                self.record('iroh ticket advertised', True)
                return
            rc = self.execute(self.node, 'cat', '/node.exit')
            if rc.returncode == 0:
                raise RuntimeError('node exited '+str(int(rc.stdout)))
            time.sleep(1)
        else:
            raise RuntimeError('node ticket deadline')
        self.record('node setup', True)

    def put(self, box, path, data):
        self.need('write private file', self.execute(box, SH, '-c',
                  'umask 077; cat > "$1"', 'sh', path, data=data))

    def transfer(self, src, path, dst, new):
        self.put(dst, new, self.need('read private file', self.execute(src, 'cat', path)))

    def arm(self, epoch):
        # Docker startup jitter otherwise shifts a scheduled cut by seconds.
        schedule = []
        for i, delay in enumerate(self.a.times):
            road = self.a.roads[i if i < 3 else 1]
            commands = []
            for ip in self.ips[road]:
                table = 'ip6tables' if ':' in ip else 'iptables'
                for chain, flag in [('OUTPUT', '-d'), ('INPUT', '-s')]:
                    commands.append([table, '-w', '-A' if i<3 else '-D',
                                     chain, flag, ip, '-j', 'DROP'])
            schedule.append([epoch + delay, commands])
        program = """
import json, subprocess, sys, time
from pathlib import Path
for i, (when, commands) in enumerate(json.loads(sys.argv[1])):
    time.sleep(max(0, when-time.monotonic()))
    began = time.monotonic()
    codes = [subprocess.run(cmd).returncode for cmd in commands]
    p = Path('/event-'+str(i))
    p.with_suffix('.new').write_text(json.dumps([began, time.monotonic(), codes]))
    p.with_suffix('.new').rename(p)
"""
        def install(box):
            self.need('schedule firewall', run(['docker','exec','-d',box,'python3','-c',
                                                program,json.dumps(schedule)]))
        list(self.pool.map(install,self.boxes))

    def event(self, i):
        def read(box):
            wait = 'until test -f "$1"; do sleep .05; done; cat "$1"'
            result = self.execute(box,'timeout','8',SH,'-c',wait,'sh','/event-'+str(i))
            began, end, codes = json.loads(self.need('scheduled firewall',result))
            if any(codes):
                raise RuntimeError('scheduled firewall command failed')
            return began, end
        return list(self.pool.map(read,self.boxes))

    def isolate(self, road):
        # Only probe sockets have this effective group. Workload sockets use root.
        gid = str(32000 + list(HOSTS).index(road))
        chain = 'RIG_' + road
        for table in ('iptables', 'ip6tables'):
            args = [[table, '-N', chain]]
            for ip in self.ips[road]:
                if (':' in ip) == (table == 'ip6tables'):
                    args.append([table, '-A', chain, '-d', ip, '-j', 'RETURN'])
            args += [[table, '-A', chain, '-j', 'REJECT'],
                     [table, '-A', 'OUTPUT', '-m', 'owner', '--gid-owner', gid, '-j', chain]]
            self.need('isolate probe', self.execute(self.client, SH, '-ec',
                      '\n'.join(' '.join(argv) for argv in args)))

    def session_probe(self, road, up, within=0):
        gid = str(32000 + list(HOSTS).index(road))
        start = CLOCK()
        args = ['timeout', '-k', '1', '45' if up else '6', 'setpriv', '--regid', gid,
                '--clear-groups', P, 'ssh', '-i', '/id', '--client-key', '/noise',
                '--pair-file', '/op', '-o', 'StrictHostKeyChecking=accept-new',
                'node://root@'+self.name, 'echo rig-online']
        tries = 0
        while True:
            tries += 1
            result = self.execute(self.client, *args, timeout=50)
            connected = result.returncode == 0 and result.stdout == b'rig-online\n'
            if connected or CLOCK()-start >= within:
                break
            time.sleep(2)
        passed = connected if up else result.returncode in (124, 69, 255) and not result.stdout
        said = result.stderr.decode(errors='replace').strip().splitlines()[-1:]
        self.record(road + ' isolated SSH ' + ('open' if up else 'cut'), passed,
                    duration=round(CLOCK()-start, 3), code=result.returncode, tries=tries,
                    **({} if passed or not said else dict(said=cut_secrets(said[0])[:200])))

    def probe(self, road, up, within=0):
        start = CLOCK()
        codes = [self.execute(self.client, 'python3', '-c', DIAL, HOSTS[road], ip).returncode
                 for ip in self.ips[road]]
        self.record(f'{road} fresh TLS dial '+('open' if up else 'cut'),
                    all(rc == (0 if up else 4) for rc in codes), codes=codes, duration=round(CLOCK()-start, 3))

        self.session_probe(road, up, within)

    def clients(self):
        dest = 'node://root@'+self.name
        flags = ['-v', '-i', '/id', '--client-key', '/noise', '--pair-file', '/op',
                 '-o', 'StrictHostKeyChecking=accept-new']
        if self.a.case in ('ssh', 'cp'):
            return [P, 'ssh', *flags, dest], [P, 'cp', *flags, '/src', dest+':/received']
        for args in (['add', 'far', '--home', '/mux', '--host-key', '/hk.pub', '--',
                      '-v', '-F', 'none', '-i', '/id', '--client-key', '/noise',
                      '--pair-file', '/op', dest],
                     ['start', '--all', '--home', '/mux', '--wait', '60']):
            self.need('mux '+args[0], self.execute(self.client, P, 'mux', *args))
        config = self.need('Host block', self.execute(self.client, P, 'mux', 'ssh-config',
                                                     'far', '--home', '/mux'))
        self.put(self.client, '/block', config)
        return ['ssh', '-v', '-F', '/block', 'far'], ['scp', '-v', '-F', '/block', '/src', 'far:/received']

    def workload(self):
        a = self.a
        command, copy = self.clients()
        self.need('source', self.execute(self.client, SH, '-ec',
                  'head -c "$1" /dev/urandom > /src', 'sh', str(a.size)))
        digest = self.need('source digest', self.execute(self.client, 'sha256sum', '/src')).split()[0]
        remote = ('echo start >> /starts; i=0; while [ "$i" -lt '+str(a.lines)+
                  ' ]; do i=$((i+1)); echo "$i"; sleep 1; done; exit 7')
        for road in a.roads:
            self.isolate(road)
        for road in a.roads:
            self.probe(road, True)
        def launch(args, log):
            return sp.Popen(['docker', 'exec', self.client, SH, '-c',
                             'exec "$@" 2> /'+log, 'sh', *args],
                            stdin=sp.DEVNULL, stdout=sp.PIPE, stderr=sp.DEVNULL)
        cmd = launch(command+[remote], 'cmd.log')
        def read():
            for line in cmd.stdout:
                if a.fault and line == b'3\n':
                    self.record('fault injected at line 3', True)
                    continue
                self.lines.append((round(CLOCK()-self.t, 3), line.rstrip(b'\n').decode('ascii','replace')))
        reader = threading.Thread(target=read, daemon=True)
        reader.start()
        start = CLOCK()
        while not self.lines and CLOCK()-start < 75 and cmd.poll() is None:
            time.sleep(.1)
        if not self.lines:
            raise RuntimeError(f'first line absent, client status {cmd.poll()}')
        # Keep the copy in flight through the first cut even on a fast pair.
        rate = max(128, int(8*a.size / (1000*max(a.lines, a.times[-1]+5))))
        self.need('copy rate', self.execute(self.client,'tc','qdisc','replace','dev','eth0',
                                            'root','tbf','rate',f'{rate}kbit','burst','64kb','latency','500ms'))
        epoch = self.t + self.lines[0][0]
        cp = launch(copy, 'copy.log')
        self.arm(epoch)
        for i, target in enumerate(a.times):
            time.sleep(max(0, epoch+target-CLOCK()))
            road = a.roads[i if i<3 else 1]
            events = self.event(i)
            at = round(max(end for _,end in events)-self.t, 3)
            first = min(began for began,_ in events)
            self.cuts.append(at)
            self.record('drop '+road if i<3 else 'restore '+road, abs(first-epoch-target) <= 1,
                        began=round(first-epoch, 3), offset=round(at-(epoch-self.t), 3), copy_active=cp.poll() is None,
                        load=os.getloadavg())
            if i == 3:
                self.need('remove pacing', self.execute(self.client, 'tc', 'qdisc', 'del',
                                                        'dev', 'eth0', 'root'))
            if i < 3:
                self.record('copy in progress at cut '+str(i+1), cp.poll() is None)
            if i == 3 and a.mode == 'full':
                self.record('second road back by 600s', at-(epoch-self.t) <= 600)
            self.jobs.append(self.pool.submit(self.probe, road, i==3, RETURN_LOGIN if i==3 else 0))
        end = epoch + max(a.times[-1], a.lines)+a.grace
        while CLOCK()<end and (cmd.poll() is None or cp.poll() is None):
            time.sleep(.5)
        reader.join(1)
        self.record('command exit', cmd.poll()==7, code=cmd.poll())
        expected = list(map(str, range(1,a.lines+1)))
        received = [line for _, line in self.lines]
        unique = set(received)
        self.record('numbered stdout', received == expected, received=len(received),
                    missing=[n for n in expected if n not in unique],
                    duplicates=len(received)-len(unique))
        starts = self.execute(self.node, 'cat', '/starts').stdout.splitlines()
        self.record('command starts', starts==[b'start'], count=len(starts))
        self.record('copy exit', cp.poll()==0, code=cp.poll())
        sizes = self.execute(self.node,SH,'-c',
                  "find / -maxdepth 1 -type f \\( -name received -o -name '.received*.part' \\) -printf '%s\\n'").stdout
        self.info['destination_bytes'] = [int(n) for n in sizes.splitlines()]
        actual = self.execute(self.node, 'sha256sum','/received').stdout.split()
        self.record('copy SHA-256', bool(actual and actual[0]==digest),
                    expected=digest.decode(), actual=actual[0].decode() if actual else None)
        self.info['pauses'] = []
        for at in self.cuts:
            before = [t for t,_ in self.lines if t <= at]
            after = [t for t,_ in self.lines if t > at]
            self.info['pauses'].append(round(min(after)-max(before), 3) if before and after else None)

    def finish(self):
        self.pool.shutdown()
        for job in self.jobs:
            try:
                job.result()
            except Exception as error:
                self.record('probe '+type(error).__name__, False)
        try:
            self.diagnostics()
        except Exception as error:
            self.record('diagnostics '+type(error).__name__, False)
        try:
            self.cleanup_pair()
        except Exception as error:
            self.record('revoke '+type(error).__name__, False)
        for box in reversed(self.boxes):
            try:
                self.record('remove '+box[-1],run(['docker','rm','-f',box]).returncode==0)
            except Exception as error:
                self.record('remove '+box[-1]+' '+type(error).__name__, False)
        self.info.update(checks=self.rows, stdout=self.lines, addresses=self.ips)
        self.info['passed'] = all(r['passed'] for r in self.rows)
        self.a.output.write_text(json.dumps(self.info, indent=2)+'\n')
        self.log.close()

    def diagnostics(self):
        if self.client in self.boxes:
            for filename in ['/cmd.log','/copy.log','/mux/mux.log']:
                data = self.execute(self.client,'tail','-c','131072',filename).stdout
                # Retain timing and event words only. Raw diagnostics stay in the box.
                for line in data.decode(errors='replace').splitlines():
                    patterns = (r'nothing came from the far end for \d+ s',
                                r'a write made no progress for \d+ s',
                                r'timed out after \d+s', r'resuming the session',
                                r'the connection to far was lost \d+ s after the start of the command',
                                r"the (?:pair's|DERP|transit) road answered first, in [0-9.]+ (?:ms|s)",
                                r'the link said nothing for [0-9.]+ s',
                                r'the session resumed after [0-9.]+ s',
                                r'the session resumes on its own roads; the last fallbacks stay off for it',
                                r'^\S+Z mux \[\d+\] \S+: (connected|the machine).*')
                    for pattern in patterns:
                        found = re.search(pattern, line)
                        if found:
                            self.info.setdefault('diagnostics', []).append([filename, found[0]])
                            print(filename, found[0], file=self.log)
                    words = re.findall(r'\b(?:relay|DERP|transit|resume|dial|timeout|failed|after|[0-9]+ms|[0-9]+s)\b',line)
                    if words:
                        stamp = re.match(r'\d{4}-\d\d-\d\dT[\d:]+Z', line)
                        print(filename, stamp[0] if stamp else '', ' '.join(words),file=self.log)

        if self.node in self.boxes:
            data = self.execute(self.node,'tail','-c','131072','/node.log').stdout
            for line in data.decode(errors='replace').splitlines():
                found = re.search(r'^([0-9.]+) .*?((?:online at|the connection to|no connection to) the DERP server.*'
                                  r'|connecting again in [0-9]+ ms)', line)
                if found:
                    at, words = round(float(found[1])-self.t, 1), cut_secrets(found[2])[:160]
                    self.info.setdefault('node', []).append([at, words])
                    print('/node.log', at, words, file=self.log)

    def cleanup_pair(self):
        if self.pair:
            # The node's own filter may still block revocation after an interruption.
            for table in ('iptables','ip6tables'):
                for chain in ('INPUT','OUTPUT'):
                    self.execute(self.node,table,'-F',chain)
            for attempt in range(1, 4):
                revoke = self.execute(self.node, P, 'relay', 'revoke', self.name)
                if revoke.returncode == 0:
                    break
                time.sleep(attempt)
            self.record('revoke pair', revoke.returncode==0, code=revoke.returncode, attempts=attempt)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--binary', type=Path, default=Path.home()/'order/podssh')
    p.add_argument('--image', help='local image ID (default first local rust image)')
    p.add_argument('--case', choices=['ssh','cp','mux-ssh','mux-scp','iroh'], default='ssh')
    p.add_argument('--mode', choices=['short','full'], default='full')
    p.add_argument('--size', type=int, help='payload bytes')
    p.add_argument('--times', help='three cut offsets and return offset in seconds, comma-separated')
    p.add_argument('--roads', default='pair,derp,transit')
    p.add_argument('--grace', type=int, help='seconds after return or last expected line')
    p.add_argument('--fault', action='store_true', help='discard numbered line 3 at receiver')
    p.add_argument('--output', type=Path, default=Path('ways-'+secrets.token_hex(4)+'.json'))
    a = p.parse_args()
    short = a.mode=='short'
    a.binary = a.binary.resolve(strict=True)
    a.lines = 60 if short else 600
    a.size = a.size if a.size is not None else (5_000_000 if short else 1_000_000_000)
    a.grace = a.grace if a.grace is not None else (65 if short else 1800)
    a.times = list(map(float,(a.times or ('10,25,40,100' if short else '60,180,300,598')).split(',')))
    a.roads = a.roads.split(',')
    if (len(a.times)!=4 or not 0<a.times[0]<a.times[1]<a.times[2]<a.times[3]
        or not all(map(math.isfinite, a.times)) or set(a.roads)!=set(HOSTS) or len(a.roads)!=3 or a.size<1 or a.grace<0):
        p.error('invalid schedule, road permutation, size or grace')
    if a.output.exists():
        p.error('output exists')
    rig = Rig(a)
    def terminate(*_):
        raise KeyboardInterrupt
    signal.signal(signal.SIGTERM, terminate)
    try:
        rig.setup()
        if a.case!='iroh':
            rig.workload()
    except (Exception, KeyboardInterrupt) as e:
        rig.record(str(e) if isinstance(e, RuntimeError) else type(e).__name__, False)
    finally:
        rig.finish()
    return int(any(not r['passed'] for r in rig.rows))


if __name__ == '__main__':
    raise SystemExit(main())
