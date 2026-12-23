"""A gate for the client's connections, to test a lost net: python tools/netgate.py PORT FILE. While FILE exists nothing goes through.
Start the client with HTTPS_PROXY=http://127.0.0.1:PORT"""
import os, socket, sys, threading, time

port, closed = int(sys.argv[1]), sys.argv[2]


def carry(a, b):
    try:
        while not os.path.exists(closed) and (data := a.recv(65536)): b.sendall(data)
    except OSError: pass
    for s in (a, b):
        try: s.close()
        except OSError: pass


def serve(client):
    head = b""
    while b"\r\n\r\n" not in head: head += client.recv(4096) or b"\r\n\r\n"
    if os.path.exists(closed) or not head.startswith(b"CONNECT "): return client.close()
    host, _, number = head.split()[1].decode().rpartition(":")
    try: far = socket.create_connection((host, int(number)), 10)
    except OSError: return client.close()
    client.sendall(b"HTTP/1.1 200 OK\r\n\r\n")
    threading.Thread(target=carry, args=(client, far), daemon=True).start(); carry(far, client)


door = socket.create_server(("127.0.0.1", port))
threading.Timer(150, os._exit, [0]).start()  # never forgotten
while True: threading.Thread(target=serve, args=(door.accept()[0],), daemon=True).start()
