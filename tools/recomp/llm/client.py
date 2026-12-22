"""One JSON-schema-bound model call through the secret-store gateway, standard library only.

claude-* models use the Anthropic Messages API, everything else the OpenAI Responses API (which the gateway takes only
streamed and unstored). The gateway address comes from secret-store_BASE_URL and the token from secret-store_TOKEN, both in
the environment, or secret-store_OP_REF (an op:// reference) read through the secret-store CLI when secret-store_TOKEN is unset;
the token is never written anywhere and is cut out of every error text.
"""
import json
import os
import subprocess
import time
import urllib.error
import urllib.request

TIMEOUT = 300
RATE_LIMIT_WAITS = 3   # the gateway's Retry-After is honoured this many times; nothing else is retried
MAX_WAIT = 60


class ApiError(Exception):
    pass


class Reply:
    def __init__(self, text, input_tokens, output_tokens, seconds=0.0):
        self.text, self.input_tokens, self.output_tokens, self.seconds = text, input_tokens, output_tokens, seconds


def op_token(ref, run=subprocess.run):
    """The secret `op read` returns for REF. Stderr is op's own message, which never carries the value."""
    try:
        p = run(["op", "read", "--no-newline", ref], capture_output=True, text=True, timeout=120, stdin=subprocess.DEVNULL)
    except (OSError, subprocess.TimeoutExpired) as e:
        raise ApiError("op read failed: %s" % type(e).__name__) from None
    if p.returncode != 0:
        raise ApiError("op read failed (exit %d): %s" % (p.returncode, (p.stderr or "").strip()[:200]))
    token = (p.stdout or "").strip()
    if not token:
        raise ApiError("op read returned an empty value")
    return token


class secret-storeClient:
    def __init__(self, model, base=None, token=None, sleep=time.sleep, op_run=subprocess.run):
        self.model = model
        self.base = (base or os.environ.get("secret-store_BASE_URL", "")).rstrip("/")
        self.sleep = sleep
        if not self.base:
            raise ApiError("secret-store_BASE_URL is not set: the secret-store gateway's address")
        self.token = token or os.environ.get("secret-store_TOKEN", "")
        if not self.token:
            ref = os.environ.get("secret-store_OP_REF")
            if not ref:
                raise ApiError("secret-store_TOKEN is not set, and neither is secret-store_OP_REF (an op:// reference to the key)")
            self.token = op_token(ref, op_run)

    def scrub(self, text):
        return str(text).replace(self.token, "[token]")

    def _open(self, path, body, headers):
        h = {"Authorization": "Bearer " + self.token, "Content-Type": "application/json", "User-Agent": "recomp-llm/1"}
        h.update(headers)
        for attempt in range(RATE_LIMIT_WAITS + 1):
            req = urllib.request.Request(self.base + path, data=json.dumps(body).encode(), headers=h)
            try:
                return urllib.request.urlopen(req, timeout=TIMEOUT)
            except urllib.error.HTTPError as e:
                detail = self.scrub(e.read().decode("utf-8", "replace")[:300])
                e.close()
                if e.code == 429 and attempt < RATE_LIMIT_WAITS:
                    try:
                        wait = float(e.headers.get("Retry-After", "10"))
                    except ValueError:
                        wait = 10.0
                    self.sleep(min(max(wait, 1.0), MAX_WAIT))
                    continue
                raise ApiError("HTTP %d: %s" % (e.code, detail)) from None
            except (urllib.error.URLError, TimeoutError, OSError) as e:
                raise ApiError("connection: %s" % self.scrub(e)) from None

    def complete(self, system, user, schema, max_output):
        t0 = time.monotonic()
        rep = (self._anthropic(system, user, max_output) if self.model.startswith("claude")
               else self._openai(system, user, schema, max_output))
        rep.seconds = time.monotonic() - t0
        return rep

    def list_models(self):
        """Every model id the gateway offers: it lists the OpenAI ones and, when asked in Anthropic's form, the Claude ones."""
        ids = set()
        for extra in ({}, {"anthropic-version": "2023-06-01"}):
            h = {"Authorization": "Bearer " + self.token, "User-Agent": "recomp-llm/1"}
            h.update(extra)
            try:
                with urllib.request.urlopen(urllib.request.Request(self.base + "/v1/models?limit=1000", headers=h), timeout=TIMEOUT) as f:
                    ids.update(m["id"] for m in json.load(f).get("data", []) if isinstance(m, dict) and "id" in m)
            except urllib.error.HTTPError as e:
                detail = self.scrub(e.read().decode("utf-8", "replace")[:300])
                e.close()
                raise ApiError("HTTP %d: %s" % (e.code, detail)) from None
            except (urllib.error.URLError, TimeoutError, OSError, ValueError) as e:
                raise ApiError("connection: %s" % self.scrub(e)) from None
        return sorted(ids)

    def _anthropic(self, system, user, max_output):
        body = {"model": self.model, "max_tokens": max_output, "system": system,
                "messages": [{"role": "user", "content": user}]}
        with self._open("/v1/messages", body, {"anthropic-version": "2023-06-01"}) as f:
            r = json.load(f)
        text = "".join(b.get("text", "") for b in r.get("content", []) if b.get("type") == "text")
        u = r.get("usage") or {}
        return Reply(text, u.get("input_tokens"), u.get("output_tokens"))

    def _openai(self, system, user, schema, max_output):
        body = {"model": self.model, "stream": True, "store": False, "max_output_tokens": max_output,
                "reasoning": {"effort": "low"},
                "input": [{"role": "system", "content": [{"type": "input_text", "text": system}]},
                          {"role": "user", "content": [{"type": "input_text", "text": user}]}],
                "text": {"format": {"type": "json_schema", "name": "routine_name", "schema": schema, "strict": True}}}
        final = None
        with self._open("/v1/responses", body, {}) as f:
            for raw in f:
                line = raw.decode("utf-8", "replace").strip()
                if not line.startswith("data:"):
                    continue
                try:
                    ev = json.loads(line[5:])
                except ValueError:
                    continue
                kind = ev.get("type", "")
                if kind == "response.completed":
                    final = ev["response"]
                elif kind in ("response.failed", "response.incomplete", "error"):
                    raise ApiError("model call ended: %s" % self.scrub(json.dumps(ev)[:300]))
        if final is None:
            raise ApiError("the stream ended with no completed response")
        text = "".join(c.get("text", "") for o in final.get("output", []) if o.get("type") == "message"
                       for c in o.get("content", []) if c.get("type") == "output_text")
        u = final.get("usage") or {}
        return Reply(text, u.get("input_tokens"), u.get("output_tokens"))
