"""A small web service to practise with, on this computer only (127.0.0.1:8766).

    python docs\\testing\\practice_service.py

It answers, until you press Ctrl+C:

    /fruit.json     to anyone
    /weather.json   only with the key "practice-key": as a token (Authorization: Bearer ...),
                    in a header X-API-Key, or as ?appid=... in the address
    /account.json   only with the name "ada" and the password "practice"
    /search.json    to a POST, with the towns whose names hold the body's "find"
    /broken.json    with an error, always
    /moved.json     by sending the caller on to /weather.json

The photo plans data.json and sign-in.json use it too. The key is made up and opens nothing else.
"""

import base64
import json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

KEY = "practice-key"
TOWNS = [
    {"town": "Bergen", "temp": 7, "sky": "rain"},
    {"town": "Lisbon", "temp": 17, "sky": "sun"},
    {"town": "Oslo", "temp": -2, "sky": "snow"},
    {"town": "Rome", "temp": 13, "sky": "cloud"},
]
FRUIT = [
    {"fruit": "Apple", "price": 1.2, "stock": 40},
    {"fruit": "Elderberry", "price": 3.5, "stock": 4},
    {"fruit": "Pear", "price": 1.4, "stock": 25},
]


class Service(BaseHTTPRequestHandler):
    def answer(self, status, value, **headers):
        body = json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        for name, text in headers.items():
            self.send_header(name, text)
        self.end_headers()
        self.wfile.write(body)

    def has_key(self, query):
        given = [self.headers.get("Authorization", "").removeprefix("Bearer "), self.headers.get("X-API-Key", "")]
        return KEY in given + query.get("appid", [])

    def do_GET(self):
        url = urlparse(self.path)
        if url.path == "/fruit.json":
            self.answer(200, {"items": FRUIT})
        elif url.path == "/weather.json":
            if self.has_key(parse_qs(url.query)):
                self.answer(200, {"data": {"towns": TOWNS}})
            else:
                self.answer(401, {"error": "This service wants a key, and does not know the one you sent."})
        elif url.path == "/account.json":
            if self.headers.get("Authorization") == "Basic " + base64.b64encode(b"ada:practice").decode():
                self.answer(200, [{"account": "Ada", "plan": "practice"}])
            else:
                self.answer(401, {"error": "Wrong name or password."})
        elif url.path == "/moved.json":
            self.answer(302, {}, Location="/weather.json")
        elif url.path == "/broken.json":
            self.answer(500, {"error": "The weather service is having a bad day."})
        else:
            self.answer(404, {"error": "Nothing here."})

    def do_POST(self):
        text = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        if urlparse(self.path).path != "/search.json":
            return self.answer(404, {"error": "Nothing here."})
        try:
            find = str(json.loads(text)["find"]).lower()
        except (ValueError, KeyError, TypeError):
            return self.answer(400, {"error": 'The body should be JSON like {"find": "o"}.'})
        self.answer(200, [t for t in TOWNS if find in t["town"].lower()])


if __name__ == "__main__":
    print("The practice service answers on http://127.0.0.1:8766 until you press Ctrl+C.", flush=True)
    try:
        ThreadingHTTPServer(("127.0.0.1", 8766), Service).serve_forever()
    except KeyboardInterrupt:
        print("Stopped.")
