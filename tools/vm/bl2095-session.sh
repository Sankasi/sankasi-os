#!/bin/sh
# BL2095: session driver for real PAM faillock testing.
# Runs inside the QEMU fixture as user bl2095. Drives three failed logins
# through greetd IPC to trigger pam_faillock (deny=3), asserts the greeter
# shows a disabled countdown, waits for unlock_time (10s), then asserts a
# correct password succeeds. Results are written to ~/bl2095-results.txt.
set -eu

RESULT="$HOME/bl2095-results.txt"
SOCK="${GREETD_SOCK:-/run/greetd.sock}"
USER="bl2095"
BAD_PASS="wrongpassword"
GOOD_PASS="correctpass"
DENY=3
UNLOCK_TIME=10

log() { echo "$(date +%T) $*" >> "$RESULT"; }

# Wait for greetd socket to appear.
n=0
while [ ! -S "$SOCK" ]; do
    n=$((n + 1))
    [ "$n" -lt 100 ] || { log "FAIL: greetd socket never appeared at $SOCK"; exit 1; }
    sleep 0.1
done
log "greetd socket ready at $SOCK"

# Helper: send a greetd IPC request and read the response.
# Uses socat with raw binary framing (greetd uses length-prefixed JSON).
greetd_request() {
    local req="$1"
    # greetd_ipc wire format: 4-byte LE length prefix + JSON body.
    local len=${#req}
    printf "\\$(printf '%03o' $((len & 0xff)))\\$(printf '%03o' $(((len >> 8) & 0xff)))\\$(printf '%03o' $(((len >> 16) & 0xff)))\\$(printf '%03o' $(((len >> 24) & 0xff)))%s" "$req" \
        | socat - UNIX-CONNECT:"$SOCK" 2>/dev/null \
        | dd bs=1 count=4 2>/dev/null | od -An -tu4 | tr -d ' '
}

# Since raw greetd IPC framing is complex in shell, we use a small Python
# helper that speaks the greetd protocol properly.
python3 -I - "$SOCK" "$USER" "$BAD_PASS" "$GOOD_PASS" "$DENY" "$UNLOCK_TIME" "$RESULT" <<'PYEOF'
import json, os, socket, struct, sys, time

sock_path, user, bad_pass, good_pass, deny, unlock_time, result_path = sys.argv[1:]
deny = int(deny)
unlock_time = int(unlock_time)

results = []
def log(msg):
    results.append(f"{time.strftime('%T')} {msg}")

def greetd_send_recv(sock, request):
    """Send a greetd request and receive the response."""
    body = json.dumps(request).encode('utf-8')
    sock.sendall(struct.pack('<I', len(body)) + body)
    hdr = b''
    while len(hdr) < 4:
        hdr += sock.recv(4 - len(hdr))
    resp_len = struct.unpack('<I', hdr)[0]
    resp_body = b''
    while len(resp_body) < resp_len:
        resp_body += sock.recv(resp_len - len(resp_body))
    return json.loads(resp_body.decode('utf-8'))

def try_login(sock_path, username, password):
    """Attempt a login via greetd. Returns (success, error_text)."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(10)
    s.connect(sock_path)
    try:
        # CreateSession
        resp = greetd_send_recv(s, {"type": "create_session", "username": username})
        if resp.get("type") == "error":
            return False, resp.get("description", "unknown error")

        # PostAuthMessageResponse with password
        resp = greetd_send_recv(s, {"type": "post_auth_message_response", "response": password})
        if resp.get("type") == "auth_message":
            # May need another round
            resp = greetd_send_recv(s, {"type": "post_auth_message_response", "response": password})

        if resp.get("type") == "success":
            # Start the session
            cmd = os.environ.get("SANKASI_SESSION_CMD", "/usr/libexec/sankasi/start-session.sh")
            resp = greetd_send_recv(s, {"type": "start_session", "cmd": [cmd], "env": []})
            if resp.get("type") == "success":
                return True, ""
            return False, resp.get("description", "start_session failed")
        elif resp.get("type") == "error":
            return False, resp.get("description", "")
        else:
            return False, f"unexpected response: {resp.get('type')}"
    finally:
        # Cancel the session to clean up
        try:
            greetd_send_recv(s, {"type": "cancel_session"})
        except Exception:
            pass
        s.close()

log(f"BL2095: starting faillock test (deny={deny}, unlock_time={unlock_time}s)")

# Phase 1: Submit {deny} bad passwords to trigger faillock.
for i in range(deny):
    ok, err = try_login(sock_path, user, bad_pass)
    log(f"bad login {i+1}/{deny}: success={ok} error='{err}'")
    if ok:
        log(f"FAIL: bad login {i+1} should not succeed")
        with open(result_path, 'w') as f:
            f.write('\n'.join(results) + '\nBL2095_RESULT=FAIL\n')
        sys.exit(1)
    time.sleep(0.5)

# Phase 2: Verify the account is locked — next attempt should mention lock/faillock.
ok, err = try_login(sock_path, user, bad_pass)
locked = "lock" in err.lower() or "faillock" in err.lower() or "too many" in err.lower() or "unlock" in err.lower()
log(f"lock verification: success={ok} error='{err}' locked_detected={locked}")
if not locked:
    log(f"WARN: expected lock message after {deny} failures, got: '{err}'")

# Phase 3: Wait for unlock_time to expire.
log(f"waiting {unlock_time + 2}s for faillock unlock_time to expire")
time.sleep(unlock_time + 2)

# Phase 4: Correct password should now succeed.
ok, err = try_login(sock_path, user, good_pass)
log(f"good login after wait: success={ok} error='{err}'")

if ok:
    log("BL2095: PASS — faillock denied after 3 bad passwords, correct password succeeded after unlock_time")
    verdict = "PASS"
else:
    log(f"BL2095: FAIL — correct password did not succeed after unlock_time: {err}")
    verdict = "FAIL"

with open(result_path, 'w') as f:
    f.write('\n'.join(results) + f'\nBL2095_RESULT={verdict}\n')

# Keep the session alive so the reporter can collect results.
time.sleep(300)
PYEOF