#!/usr/bin/python3 -I
"""Real systemd + NSS + PAM + logind test, only in the disposable BL542 VM."""
import ctypes as C
import json
import os
import pwd
import socket
import struct
import subprocess
import sys
import time
from pathlib import Path

assert Path('/sys/class/dmi/id/product_name').read_text().strip() in ('Standard PC (Q35 + ICH9, 2009)', 'Standard PC (i440FX + PIIX, 1996)'), 'QEMU only'
PAM = C.CDLL('libpam.so.0')
CALLBACK = C.CFUNCTYPE(C.c_int, C.c_int, C.c_void_p, C.c_void_p, C.c_void_p)
@CALLBACK
def no_password(n, messages, responses, data):
    return 19  # PAM_CONV_ERR: guest must never need a password
class Conv(C.Structure):
    _fields_ = [('conv', CALLBACK), ('data', C.c_void_p)]
PAM.pam_start.argtypes=[C.c_char_p,C.c_char_p,C.POINTER(Conv),C.POINTER(C.c_void_p)]
for fn in ['pam_authenticate','pam_acct_mgmt','pam_open_session','pam_close_session','pam_setcred','pam_end']:
    getattr(PAM,fn).argtypes=[C.c_void_p,C.c_int]
PAM.pam_putenv.argtypes=[C.c_void_p,C.c_char_p]
PAM.pam_set_item.argtypes=[C.c_void_p,C.c_int,C.c_void_p]
PAM.pam_getenv.argtypes=[C.c_void_p,C.c_char_p]; PAM.pam_getenv.restype=C.c_char_p

class Login:
    def __init__(self,user='guest',remote=False):
        self.h=C.c_void_p();self.conv=Conv(no_password,None)
        assert PAM.pam_start(b'sankasi-login',user.encode(),C.byref(self.conv),C.byref(self.h))==0
        if remote: assert PAM.pam_set_item(self.h,4,C.c_char_p(b'not-local.example'))==0
    def call(self,fn,flags=0):
        code=getattr(PAM,fn)(self.h,flags)
        assert code==0,(fn,code)
    def open(self):
        assert PAM.pam_set_item(self.h,3,C.c_char_p(b'tty7'))==0
        for env in ['XDG_SESSION_CLASS=user','XDG_SESSION_TYPE=wayland','XDG_SEAT=seat0','XDG_VTNR=7','HOME=/','USER=guest','LOGNAME=guest']:
            assert PAM.pam_putenv(self.h,env.encode())==0
        trace('open_session begin');self.call('pam_open_session');trace('open_session accepted')
        env=dict(os.environ)
        for name in ['XDG_RUNTIME_DIR','XDG_SESSION_ID']:
            value=PAM.pam_getenv(self.h,name.encode());assert value,name
            env[name]=value.decode()
        uid=pwd.getpwnam('guest').pw_uid
        assert subprocess.check_output(['loginctl','show-session',env['XDG_SESSION_ID'],'-p','User','--value'],text=True).strip()==str(uid)
        home=Path('/run/sankasi-guest/home');assert not (home/'private.txt').exists()
        assert subprocess.check_output(['findmnt','-n','-o','FSTYPE','-T',str(home)],text=True).strip()=='tmpfs'
        def demote():
            os.initgroups('guest',uid);os.setgid(uid);os.setuid(uid)
        trace('user manager '+subprocess.run(['systemctl','show',f'user@{uid}.service','-p','ActiveState,SubState,Result'],capture_output=True,text=True).stdout.replace('\n',';'))
        trace('manager journal '+subprocess.run(['journalctl','-b','-u',f'user@{uid}.service','--no-pager','-n','15','-o','cat'],capture_output=True,text=True).stdout)
        payload=subprocess.run(['/usr/libexec/sankasi/guest-session'],env=env,preexec_fn=demote,capture_output=True,text=True,timeout=30)
        trace('payload result '+str(payload.returncode)+' '+payload.stdout+' '+payload.stderr)
        payload.check_returncode()
        assert (home/'private.txt').read_text()=='private guest data\n'
        assert (home/'payload-ok').read_text().splitlines()==[str(home),env['XDG_SESSION_ID']]
        child=int((home/'child-pid').read_text())
        return dict(uid=uid,sid=env['XDG_SESSION_ID'],child=child)

def trace(message):
    with open('/dev/ttyS0','w') as console:
        console.write(f"BL542_TRACE pid={os.getpid()} {message}\n");console.flush()
        import termios;termios.tcdrain(console.fileno())
def emit(**data):
    trace(str(data));print(json.dumps(data),flush=True)
def worker():
    trace('worker entered '+str(sys.argv));os.setsid();login=Login();trace('auth begin');login.call('pam_authenticate');trace('auth accepted');login.call('pam_acct_mgmt');login.call('pam_setcred',2)
    emit(phase='auth',uid=pwd.getpwnam('guest').pw_uid)
    cmd=input();trace('worker command '+cmd)
    if cmd=='cancel':os._exit(0)
    assert cmd=='open';data=login.open();emit(phase='open',**data)
    cmd=input()
    if cmd=='crash':os._exit(99)
    assert cmd=='close';login.call('pam_close_session');login.call('pam_setcred',4);login.call('pam_end');emit(phase='closed')

def no_guest():
    try:pwd.getpwnam('guest');return False
    except KeyError:return not Path('/run/sankasi-guest').exists()
def wait_clean(child=None,uid=None):
    end=time.monotonic()+20
    while time.monotonic()<end:
        if no_guest():
            assert not Path('/run/sankasi-guest-control/state.json').exists(), 'guest state leaked'
            if uid is not None:
                assert not Path(f'/run/systemd/system/user@{uid}.service.d/50-sankasi-guest.conf').exists(), 'user-manager override leaked'
                assert not Path(f'/run/user/{uid}').exists(), 'guest runtime leaked'
            if child:
                try:
                    # Zombie descendants are dead, awaiting init reaping.
                    assert Path(f'/proc/{child}/stat').read_text().split(')')[1].split()[0]=='Z'
                except FileNotFoundError:pass
            return
        time.sleep(.1)
    raise AssertionError('guest identity/home leaked after logout')
def run_cycle(mode):
    proc=subprocess.Popen([sys.executable,__file__,'worker'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
    auth=json.loads(proc.stdout.readline());assert auth['phase']=='auth'
    assert 61184<=auth['uid']<=65519
    assert not any(x.startswith('guest:') for x in Path('/etc/passwd').read_text().splitlines())
    second=Login();assert PAM.pam_authenticate(second.h,0)!=0;second.call('pam_end')
    proc.stdin.write('cancel\n' if mode=='cancel' else 'open\n');proc.stdin.flush()
    opened=None
    if mode!='cancel':
        opened=json.loads(proc.stdout.readline());assert opened['phase']=='open'
        proc.stdin.write(mode+'\n');proc.stdin.flush()
        if mode=='close':assert json.loads(proc.stdout.readline())['phase']=='closed'
    assert proc.wait(timeout=30)==(99 if mode=='crash' else 0)
    wait_clean(opened['child'] if opened else None,auth['uid'])
    if opened:
        result=subprocess.run(['loginctl','show-session',opened['sid']],capture_output=True)
        assert result.returncode!=0,'logind session leaked'
    trace(f'PASS BL542 lifecycle {mode} uid {auth["uid"]}')

def greeter_client():
    # A minimal root test greeter talks to the actual greetd daemon. Production
    # uses the unprivileged rendered greeter tested separately in Rust.
    marker=Path('/run/bl542-greetd-client.json')
    if marker.exists():
        time.sleep(120);return
    def request(sock,data):
        payload=json.dumps(data).encode()
        sock.sendall(struct.pack('<I',len(payload))+payload)
        def read(n):
            data=b''
            while len(data)<n:
                chunk=sock.recv(n-len(data));assert chunk,'greetd disconnected'
                data+=chunk
            return data
        return json.loads(read(struct.unpack('<I',read(4))[0]))
    with socket.socket(socket.AF_UNIX) as sock:
        sock.connect(os.environ['GREETD_SOCK'])
        created=request(sock,dict(type='create_session',username='guest'))
        assert created==dict(type='success'),created
        uid=pwd.getpwnam('guest').pw_uid
        started=request(sock,dict(type='start_session',cmd=['/usr/libexec/sankasi/guest-session'],
                                  env=['XDG_SESSION_TYPE=wayland','XDG_SESSION_DESKTOP=sankasi','BL542_DAEMON_PAYLOAD=1']))
        assert started==dict(type='success'),started
        marker.write_text(json.dumps(dict(uid=uid)))

def daemon_cycle():
    config=Path('/run/bl542-greetd.toml')
    config.write_text('''[general]
service = "sankasi-login"
runfile = "/run/bl542-greetd.run"
[terminal]
vt = 8
switch = true
[default_session]
command = "/usr/local/libexec/bl542-verify client"
user = "root"
''')
    with open('/run/bl542-greetd.log','w') as log:
        daemon=subprocess.Popen(['/usr/sbin/greetd','-c',str(config),'-s','/run/bl542-greetd.sock'],stdout=log,stderr=log)
        try:
            end=time.monotonic()+30;opened=None
            while time.monotonic()<end:
                home=Path('/run/sankasi-guest/home')
                if (home/'payload-ok').exists():
                    uid=json.loads(Path('/run/bl542-greetd-client.json').read_text())['uid']
                    opened=dict(uid=uid,child=int((home/'child-pid').read_text()),sid=(home/'payload-ok').read_text().splitlines()[1])
                    break
                assert daemon.poll() is None,Path('/run/bl542-greetd.log').read_text()
                time.sleep(.05)
            assert opened,('actual greetd payload did not start',Path('/run/bl542-greetd.log').read_text(),subprocess.run(['ps','-eo','pid,ppid,args','--forest'],capture_output=True,text=True).stdout[-5000:])
            wait_clean(opened['child'],opened['uid'])
            assert subprocess.run(['loginctl','show-session',opened['sid']],capture_output=True).returncode!=0
            trace('PASS BL542 actual greetd IPC, PAM account/credentials, session wrapper and logout')
        finally:
            daemon.terminate();daemon.wait(timeout=10)
            trace('actual greetd stderr '+Path('/run/bl542-greetd.log').read_text())
            trace('actual greetd journal '+subprocess.run(['journalctl','-b','--no-pager','-n','100','-o','cat'],capture_output=True,text=True).stdout)

def main():
    trace('controller entered '+str(sys.argv));before=Path('/etc/passwd').read_bytes()
    assert no_guest()
    # BL10095: guest login is off by default. With /etc/sankasi/guest-login gone - a fresh install - the guest is
    # rejected at the gate and no transient identity is made; with the file the administrator wrote, it works.
    enabled=Path('/etc/sankasi/guest-login')
    assert enabled.exists() and enabled.read_text().strip()=='yes', 'the test machine must have guest login enabled'
    saved=Path('/run/guest-login.saved');saved.write_text(enabled.read_text())
    try:
        enabled.unlink()
        off=Login();assert PAM.pam_authenticate(off.h,0)!=0;off.call('pam_end')
        assert no_guest(), 'guest login was accepted with /etc/sankasi/guest-login removed'
        trace('PASS BL10095 a fresh install (no /etc/sankasi/guest-login) rejects the guest')
    finally:
        enabled.write_text(saved.read_text())   # /etc and /run are different filesystems: copy back, never rename
        saved.unlink()
    assert enabled.read_text().strip()=='yes', 'guest login was not restored after the off-by-default check'
    for user,remote in [('root',False),('guest',True)]:
        login=Login(user,remote);assert PAM.pam_authenticate(login.h,0)!=0;login.call('pam_end');assert no_guest()
    trace('PASS BL542 normal-user and remote guest cannot bypass authentication')
    for mode in ['close','close','cancel','crash']:run_cycle(mode)
    daemon_cycle()
    assert Path('/etc/passwd').read_bytes()==before,'persistent passwd file changed'
    assert not Path('/home/guest').exists()
    # Refuse an administrator-defined account, never turn it into passwordless guest.
    subprocess.run(['useradd','--no-create-home','--uid','60000','guest'],check=True)
    try:
        login=Login();assert PAM.pam_authenticate(login.h,0)!=0;login.call('pam_end')
        assert pwd.getpwnam('guest').pw_uid==60000
        assert not Path('/run/sankasi-guest').exists()
    finally:subprocess.run(['userdel','guest'],check=True)
    assert Path('/etc/passwd').read_bytes()==before
    trace('PASS BL542 static-account collision refused; passwd unchanged; no persistent home')
    trace('BL542_VM_RESULT PASS')

if __name__=='__main__':
    if sys.argv[1:]==['client']:
        greeter_client()
    elif sys.argv[1:]==['worker']:
        try:worker()
        except BaseException as error:
            trace('worker error '+repr(error));raise
    else:
        try:main()
        except BaseException as error:
            trace('controller error '+repr(error));import traceback;traceback.print_exc()
            trace(subprocess.run(['journalctl','-b','--no-pager','-n','100','-o','cat'],capture_output=True,text=True).stdout)
            trace('BL542_VM_RESULT FAIL')
        finally:
            trace('controller finally');time.sleep(3);subprocess.run(['systemctl','poweroff'])
