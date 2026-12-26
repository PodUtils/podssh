package main

import (
	"encoding/json"
	"io"
	"net"
	"os"
	"sort"
	"time"
)

// echoServer answers each byte; after a first byte 'S' it only swallows, after 'F' it only sends.
func echoServer() (string, error) {
	ln, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		return "", err
	}
	go func() {
		for {
			c, err := ln.Accept()
			if err != nil {
				return
			}
			go func() {
				defer c.Close()
				var kind [1]byte
				if _, err := io.ReadFull(c, kind[:]); err != nil {
					return
				}
				switch kind[0] {
				case 'F':
					for buf := make([]byte, 64<<10); ; {
						if _, err := c.Write(buf); err != nil {
							return
						}
					}
				case 'E':
					io.Copy(struct{ io.Writer }{c}, c)
				}
			}()
		}
	}()
	return ln.Addr().String(), nil
}

func roundTrips(address string, n int) (ms []float64, err error) {
	c, err := net.Dial("tcp4", address)
	if err != nil {
		return nil, err
	}
	defer c.Close()
	c.Write([]byte{'E'})
	b := []byte{1}
	for i := 0; i <= n; i++ {
		t := time.Now()
		c.Write(b)
		if _, err := io.ReadFull(c, b); err != nil {
			return nil, err
		}
		if i > 0 { // the first one waits for the handshake
			ms = append(ms, float64(time.Since(t).Microseconds())/1000)
		}
	}
	sort.Float64s(ms)
	return ms, nil
}

func megabytesASecond(address string, d time.Duration) (float64, error) {
	c, err := net.Dial("tcp4", address)
	if err != nil {
		return 0, err
	}
	defer c.Close()
	c.Write([]byte{'F'})
	buf := make([]byte, 256<<10)
	if _, err := c.Read(buf); err != nil {
		return 0, err
	}
	total, t := 0, time.Now()
	for time.Since(t) < d {
		n, err := c.Read(buf)
		if err != nil {
			return 0, err
		}
		total += n
	}
	return float64(total) / 1e6 / time.Since(t).Seconds(), nil
}

func selftest() error {
	target, err := echoServer()
	if err != nil {
		return err
	}
	free, _ := net.Listen("tcp4", "127.0.0.1:0")
	listen := free.Addr().String()
	free.Close()
	r, err := newRoute("t=" + listen + "=" + target)
	if err != nil {
		return err
	}
	routes := map[string]*route{"t": r}
	out := map[string]any{}
	row := func(name, address string, n int) error {
		ms, err := roundTrips(address, n)
		if err == nil {
			out[name] = map[string]float64{"n": float64(n), "p50_ms": ms[n/2], "p95_ms": ms[n*95/100], "max_ms": ms[n-1]}
		}
		return err
	}
	if err := row("no_proxy", target, 2000); err != nil {
		return err
	}
	for _, delay := range []string{"0", "45", "145"} {
		control(routes, []string{"set", "t", delay, "0"})
		n := map[string]int{"0": 2000, "45": 100, "145": 50}[delay]
		if err := row("one_way_"+delay+"_ms", listen, n); err != nil {
			return err
		}
	}
	for _, c := range [][3]string{{"no_proxy_MBps", "", ""}, {"no_limit_MBps", "0", "0"}, {"limit_100_mbit_MBps", "0", "100"},
		{"limit_100_mbit_145_ms_MBps", "145", "100"}} {
		address := target
		if c[1] != "" {
			address = listen
			control(routes, []string{"set", "t", c[1], c[2]})
		}
		v, err := megabytesASecond(address, 2*time.Second)
		if err != nil {
			return err
		}
		out[c[0]] = v
	}
	return json.NewEncoder(os.Stdout).Encode(out)
}
