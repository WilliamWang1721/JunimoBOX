package main

import (
	"net"
	"testing"
	"time"
)

func TestGamePackets(t *testing.T) {
	var session gameSocket
	defer session.close()
	gamesock, err := net.ListenPacket("udp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	peer, err := net.ListenPacket("udp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer peer.Close()
	events := make(chan packetEvent, 4)
	session.bind(42, gamesock, func(ev packetEvent) { ev.Data = append([]byte(nil), ev.Data...); events <- ev })
	bound := <-events
	if bound.Event != "bound" || bound.Session != 42 || bound.Addr != gamesock.LocalAddr().String() {
		t.Fatal(bound)
	}
	if err := session.write(cmdMsg{Session: 41, Addr: peer.LocalAddr().String(), Data: []byte("old")}); err != nil {
		t.Fatal(err)
	}
	if err := session.write(cmdMsg{Session: 42, Addr: peer.LocalAddr().String(), Data: []byte("game")}); err != nil {
		t.Fatal(err)
	}
	peer.SetDeadline(time.Now().Add(2 * time.Second))
	var data [64]byte
	n, from, err := peer.ReadFrom(data[:])
	if err != nil || string(data[:n]) != "game" || from.String() != bound.Addr {
		t.Fatalf("unexpected packet %v, %v", data[:n], err)
	}
	if _, err = peer.WriteTo([]byte("reply"), from); err != nil {
		t.Fatal(err)
	}
	select {
	case ev := <-events:
		if ev.Event != "packet" || ev.Session != 42 || ev.Addr != peer.LocalAddr().String() || string(ev.Data) != "reply" {
			t.Fatal(ev)
		}
	case <-time.After(2 * time.Second):
		t.Fatal("no response")
	}
}
