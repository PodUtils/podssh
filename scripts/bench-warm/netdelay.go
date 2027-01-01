// netdelay is the stand-in for a far machine's network: TCP routes with a fixed one-way delay and an optional rate, which keep order and
// can be cut, frozen, refused or dropped on command. It is also the program that a client uses as its way (`netdelay pipe HOST:PORT`).
//
//	netdelay serve CONTROL NAME=LISTEN=TARGET ...   CONTROL and LISTEN are 127.0.0.1:PORT; the commands are at `control`
//	netdelay pipe HOST:PORT                         joins stdin and stdout with one connection
//	netdelay selftest                               its own delay and throughput, as JSON
package main

import (
	"bufio"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"math/rand/v2"
	"net"
	"os"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"time"
)

const (
	queueLimit = 50 * time.Millisecond // what waits for the rate before the sender is held, as in a router with a small buffer
	inFlight   = 64 << 20              // bytes on the way in one direction of one connection
	socketBuf  = 256 << 10             // a larger buffer here would hide a queue that no real network has
)

type route struct {
	name, listen, target string
	mu                   sync.Mutex
	delay                time.Duration
	loss                 float64
	rate                 float64 // bytes a second, 0 = no limit
	next                 [2]time.Time
	conns                map[*link]bool
	ln                   net.Listener
	frozenUntil          time.Time // for new connections
	dropping             bool
	bytes                [2]atomic.Int64
	accepted             atomic.Int64
}

// link is one connection: near is the client's end, far the server's.
type link struct {
	r         *route
	near, far net.Conn
	mu        sync.Mutex
	frozen    time.Time
	drop      bool
	done      chan struct{}
	once      sync.Once
	born      time.Time
}

type chunk struct {
	due  time.Time
	data []byte // nil: the end
}

func small(network, address string, c syscall.RawConn) error {
	return c.Control(func(fd uintptr) { setBuffer(fd, socketBuf) })
}

func (r *route) open() error {
	lc := net.ListenConfig{Control: small}
	ln, err := lc.Listen(context.Background(), "tcp4", r.listen)
	if err != nil {
		return err
	}
	r.mu.Lock()
	r.ln = ln
	r.mu.Unlock()
	go func() {
		for {
			c, err := ln.Accept()
			if err != nil {
				return
			}
			r.accepted.Add(1)
			go r.carry(c)
		}
	}()
	return nil
}

func (r *route) carry(near net.Conn) {
	l := &link{r: r, near: near, done: make(chan struct{}), born: time.Now()}
	r.mu.Lock()
	l.frozen, l.drop = r.frozenUntil, r.dropping
	delay := r.delay
	r.conns[l] = true
	r.mu.Unlock()
	defer func() {
		r.mu.Lock()
		delete(r.conns, l)
		r.mu.Unlock()
	}()
	// TCP's own handshake costs a round trip on a real way, and the server has the connection half a round trip later.
	ready := l.born.Add(3 * delay)
	if !l.wait(ready) {
		near.Close()
		return
	}
	d := net.Dialer{Control: small, Timeout: 5 * time.Second}
	far, err := d.Dial("tcp4", r.target)
	if err != nil {
		reset(near)
		return
	}
	l.mu.Lock()
	l.far = far
	l.mu.Unlock()
	var wg sync.WaitGroup
	wg.Add(2)
	go func() { defer wg.Done(); l.pump(near, far, 0) }()
	go func() { defer wg.Done(); l.pump(far, near, 1) }()
	wg.Wait()
	l.close()
}

// wait sleeps until t and while the link is frozen. False: the link was cut.
func (l *link) wait(t time.Time) bool {
	for {
		l.mu.Lock()
		until := l.frozen
		l.mu.Unlock()
		if t.After(until) {
			until = t
		}
		d := time.Until(until)
		if d <= 0 {
			select {
			case <-l.done:
				return false
			default:
				return true
			}
		}
		timer := time.NewTimer(min(d, 100*time.Millisecond))
		select {
		case <-l.done:
			timer.Stop()
			return false
		case <-timer.C:
		}
	}
}

func (l *link) pump(from, to net.Conn, dir int) {
	queue := make(chan chunk, 1<<14)
	var waiting atomic.Int64
	go func() {
		defer close(queue)
		for {
			buf := make([]byte, 32<<10)
			n, err := from.Read(buf)
			now := time.Now()
			l.mu.Lock()
			drop := l.drop
			l.mu.Unlock()
			r := l.r
			r.mu.Lock()
			due, backlog := now, time.Duration(0)
			if r.rate > 0 && n > 0 {
				if r.next[dir].Before(now) {
					r.next[dir] = now
				}
				r.next[dir] = r.next[dir].Add(time.Duration(float64(n) / r.rate * 1e9))
				due, backlog = r.next[dir], r.next[dir].Sub(now)
			}
			due = due.Add(r.delay)
			// Approximate retransmission on an ordered byte stream. A lost
			// read holds the queue one extra RTT. TCP congestion is unchanged.
			if r.loss > 0 && n > 0 && rand.Float64()*100 < r.loss {
				due = due.Add(2 * r.delay)
			}
			r.mu.Unlock()
			if n > 0 && !drop {
				r.bytes[dir].Add(int64(n))
				waiting.Add(int64(n))
				select {
				case queue <- chunk{due, buf[:n]}:
				case <-l.done:
					return
				}
			}
			if err != nil {
				if !drop {
					select {
					case queue <- chunk{due, nil}:
					case <-l.done:
					}
				}
				return
			}
			for backlog > queueLimit || waiting.Load() > inFlight {
				time.Sleep(time.Millisecond)
				backlog -= time.Millisecond
				select {
				case <-l.done:
					return
				default:
				}
			}
		}
	}()
	for c := range queue {
		if !l.wait(c.due) {
			return
		}
		if c.data == nil {
			to.(*net.TCPConn).CloseWrite()
			return
		}
		if _, err := to.Write(c.data); err != nil {
			l.close()
			return
		}
		waiting.Add(-int64(len(c.data)))
	}
	<-l.done // dropped: nobody learns of the end
}

func reset(c net.Conn) {
	if c != nil {
		c.(*net.TCPConn).SetLinger(0)
		c.Close()
	}
}

func (l *link) close() {
	l.once.Do(func() { close(l.done) })
	l.mu.Lock()
	defer l.mu.Unlock()
	l.near.Close()
	if l.far != nil {
		l.far.Close()
	}
}

// Server ends whose client is gone, for the server that still believes in the connection.
var held struct {
	sync.Mutex
	conns []net.Conn
}

func (r *route) all() (out []*link) {
	r.mu.Lock()
	defer r.mu.Unlock()
	for l := range r.conns {
		out = append(out, l)
	}
	return
}

// control: one line, one JSON answer.
//
//	set NAME DELAY_MS RATE_MBIT   stats NAME   cut NAME [one]
//	freeze NAME SECONDS [all]     what is open stands still; with `all` new connections too
//	refuse NAME SECONDS           nothing listens
//	drop NAME on|off              bytes vanish and no end is told; new connections too
//	halfcut NAME                  the client sees the end, the server does not; `reap` ends the server's side
func control(routes map[string]*route, words []string) (any, error) {
	if len(words) == 1 && words[0] == "reap" {
		held.Lock()
		defer held.Unlock()
		n := len(held.conns)
		for _, c := range held.conns {
			reset(c)
		}
		held.conns = nil
		return map[string]int{"reaped": n}, nil
	}
	if len(words) < 2 || routes[words[1]] == nil {
		return nil, fmt.Errorf("no such command or route: %q", words)
	}
	r, args := routes[words[1]], words[2:]
	number := func(i int) float64 {
		if i >= len(args) {
			return 0
		}
		v, _ := strconv.ParseFloat(args[i], 64)
		return v
	}
	seconds := time.Duration(number(0) * float64(time.Second))
	switch words[0] {
	case "set":
		r.mu.Lock()
		r.loss = number(2)
		r.delay, r.rate = time.Duration(number(0)*float64(time.Millisecond)), number(1)*1e6/8
		r.mu.Unlock()
	case "stats":
		return map[string]int64{"up": r.bytes[0].Load(), "down": r.bytes[1].Load(), "accepted": r.accepted.Load(), "open": int64(len(r.all()))}, nil
	case "cut":
		n := 0
		for _, l := range r.all() {
			l.once.Do(func() { close(l.done) })
			l.mu.Lock()
			reset(l.near)
			reset(l.far)
			l.mu.Unlock()
			n++
			if len(args) == 1 && args[0] == "one" {
				break
			}
		}
		return map[string]int{"cut": n}, nil
	case "halfcut":
		n := 0
		for _, l := range r.all() {
			l.mu.Lock()
			far := l.far
			l.far = nil
			l.mu.Unlock()
			if far != nil {
				// The pump that reads the server's end must not see it close, so it is kept open here.
				held.Lock()
				held.conns = append(held.conns, far)
				held.Unlock()
			}
			l.once.Do(func() { close(l.done) })
			reset(l.near)
			n++
		}
		return map[string]int{"cut": n}, nil
	case "freeze":
		until := time.Now().Add(seconds)
		if len(args) > 1 && args[1] == "all" {
			r.mu.Lock()
			r.frozenUntil = until
			r.mu.Unlock()
		}
		for _, l := range r.all() {
			l.mu.Lock()
			l.frozen = until
			l.mu.Unlock()
		}
	case "refuse":
		r.mu.Lock()
		r.ln.Close()
		r.mu.Unlock()
		time.AfterFunc(seconds, func() {
			for i := 0; i < 50 && r.open() != nil; i++ {
				time.Sleep(20 * time.Millisecond)
			}
		})
	case "drop":
		on := len(args) > 0 && args[0] == "on"
		r.mu.Lock()
		r.dropping = on
		r.mu.Unlock()
		if on { // what was dropped once stays broken
			for _, l := range r.all() {
				l.mu.Lock()
				l.drop = true
				l.mu.Unlock()
			}
		}
	default:
		return nil, fmt.Errorf("no such command: %s", words[0])
	}
	return map[string]bool{"ok": true}, nil
}

func newRoute(text string) (*route, error) {
	f := strings.Split(text, "=")
	if len(f) != 3 {
		return nil, fmt.Errorf("a route is NAME=LISTEN=TARGET, not %q", text)
	}
	r := &route{name: f[0], listen: f[1], target: f[2], conns: map[*link]bool{}}
	return r, r.open()
}

func serve(address string, specs []string) error {
	routes := map[string]*route{}
	for _, s := range specs {
		r, err := newRoute(s)
		if err != nil {
			return err
		}
		routes[r.name] = r
	}
	ln, err := net.Listen("tcp4", address)
	if err != nil {
		return err
	}
	for {
		c, err := ln.Accept()
		if err != nil {
			return err
		}
		go func() {
			defer c.Close()
			for s := bufio.NewScanner(c); s.Scan(); {
				answer, err := control(routes, strings.Fields(s.Text()))
				if err != nil {
					answer = map[string]string{"error": err.Error()}
				}
				text, _ := json.Marshal(answer)
				if _, err := c.Write(append(text, '\n')); err != nil {
					return
				}
			}
		}()
	}
}

func pipe(address string) error {
	c, err := net.DialTimeout("tcp4", address, 10*time.Second)
	if err != nil {
		return err
	}
	go func() {
		io.CopyBuffer(struct{ io.Writer }{c}, struct{ io.Reader }{os.Stdin}, make([]byte, 64<<10))
		c.(*net.TCPConn).CloseWrite()
	}()
	io.CopyBuffer(struct{ io.Writer }{os.Stdout}, struct{ io.Reader }{c}, make([]byte, 64<<10))
	return nil
}

func main() {
	err := fmt.Errorf("usage: netdelay serve CONTROL NAME=LISTEN=TARGET ... | pipe HOST:PORT | selftest")
	switch a := os.Args[1:]; {
	case len(a) > 2 && a[0] == "serve":
		err = serve(a[1], a[2:])
	case len(a) == 2 && a[0] == "pipe":
		err = pipe(a[1])
	case len(a) == 1 && a[0] == "selftest":
		err = selftest()
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, "netdelay:", err)
		os.Exit(1)
	}
}
