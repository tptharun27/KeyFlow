"""Exercise the bundled controller and Java QR/HTTP code without a phone."""
from pathlib import Path
from playwright.sync_api import expect
import subprocess
import base64
import os
import zipfile


def companion(browser, pc, remote, folder, errors):
    target = Path('target/v3')
    source = Path('android/src/io/github/tptharun27/keyflow')
    lib = target/'zxing.jar'
    classes = target/'bridge-test'
    classes.mkdir(exist_ok=True)
    subprocess.run(['javac', '--release', '8', '-cp', lib, '-d', classes,
                    source/'Decode.java', source/'Link.java', 'android/tests/Bridge.java'], check=True)
    with zipfile.ZipFile('dist/KeyFlow-3.0.1-Android.apk') as package:
        assets = {name: package.read('assets/'+name) for name in ['index.html','app.js','cipher.js','style.css','mark.png']}
        for name in ('index.html','app.js','cipher.js','style.css'):
            assert assets[name]==(Path('web')/name).read_bytes(), 'Rebuild APK first'
    with subprocess.Popen(['java','-cp',str(classes)+os.pathsep+str(lib),'io.github.tptharun27.keyflow.Bridge',
                           remote.split(':')[-1]],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True) as java:
        try:
            def rpc(data):
                java.stdin.write(data+'\n')
                java.stdin.flush()
                line = java.stdout.readline().strip()
                assert line
                return line
            pc.locator('#expand').click()
            png=pc.locator('#bigQR').screenshot()
            pc.locator('#big [data-close]').click()
            key=rpc('qr '+base64.b64encode(png).decode())
            mobile=browser.new_page(viewport={'width':390,'height':818},has_touch=True)
            mobile.on('pageerror',lambda e:errors.append(str(e)))
            mobile.set_default_timeout(8500)
            def asset(route):
                name=route.request.url.split('/')[-1]
                mime={'html':'text/html','js':'text/javascript','css':'text/css','png':'image/png'}
                route.fulfill(body=assets[name],content_type=mime[name.split('.')[-1]]+'; charset=utf-8')
            mobile.route('https://keyflow.invalid/**',asset)
            def bridge(message):
                action=message['action']
                if action=='theme': return True
                if action=='check': return {'available':False}
                if action=='scan': return {'key':key,'model':'Test Android'}
                assert action=='post'
                return rpc(message['value'])
            mobile.expose_function('replyNative',bridge)
            mobile.add_init_script("""addEventListener('load',()=>{
                const pipe=new MessageChannel();
                pipe.port1.onmessage=async e=>{
                    const message=JSON.parse(e.data);
                    pipe.port1.postMessage(JSON.stringify({id:message.id,result:await replyNative(message)}));
                };
                window.postMessage('KeyFlow',location.origin,[pipe.port2]);
            });""")
            mobile.goto('https://keyflow.invalid/index.html')
            mobile.screenshot(path=target/'connect.png')
            mobile.locator('#menu').click()
            mobile.locator('#navUpdate').click()
            mobile.locator('#check').click()
            expect(mobile.locator('#updateMsg')).to_contain_text('up to date')
            mobile.locator('#light').click()
            mobile.locator('#options [data-close]').click()
            mobile.locator('#camera').click()
            expect(pc.locator('#pairTitle')).to_have_text('Pair with Test Android?')
            expect(mobile.locator('#matchCode')).to_have_text(pc.locator('#pcCode').inner_text())
            pc.locator('#acceptPhone').click()
            expect(mobile.locator('#controller')).to_be_visible()
            mobile.locator('#text').fill('Hello from Android')
            mobile.screenshot(path=target/'mobile.png')
            mobile.locator('#go').click()
            expect(mobile.locator('#live')).to_contain_text('Starting in')
            mobile.locator('#halt').click()
            expect(mobile.locator('#live')).to_have_text('Typing stopped')
            mobile.locator('#forget').click()
            expect(mobile.locator('#camera')).to_be_visible()
            expect(pc.locator('#revoke')).to_be_hidden()
            mobile.close()
            print('APK UI, JVM QR decode, private address checks and encrypted control passed')
        finally:
            java.stdin.close()
            java.wait(timeout=10)
