"""Uses loopback listeners and a disposable phone directory. No OS keystrokes."""
from pathlib import Path
import os
import sys
import json
import urllib.request
import urllib.error
import re
import cv2
import numpy as np


def browser(folder):
    from playwright.sync_api import sync_playwright, expect
    local = 'http://127.0.0.1:' + os.environ.pop('TEST_LOCAL')
    remote = 'http://127.0.0.1:' + os.environ.pop('TEST_PHONE')
    desktop = os.environ.pop('TEST_DESKTOP')
    with sync_playwright() as pw:
        b = pw.chromium.launch(channel="msedge", headless=True)
        errors=[]
        pc = b.new_page(viewport={'width':1060,'height':740})
        phone = b.new_page(viewport={'width':360,'height':780},
                           user_agent="Mozilla/5.0 (Linux; Android 14) Chrome/130 Mobile")
        for page in (pc,phone):
            page.set_default_timeout(6000)
            page.on('pageerror',lambda e:errors.append(str(e)))
        pc.add_init_script("window.desktopToken="+json.dumps(desktop))
        pc.goto(local)
        def qr_url():
            image=pc.locator('#qr')
            expect(image).to_be_visible()
            pc.wait_for_function("document.getElementById('qr').naturalWidth>0")
            png=image.screenshot()
            pixels=cv2.imdecode(np.frombuffer(png,dtype=np.uint8),cv2.IMREAD_COLOR)
            url=cv2.QRCodeDetector().detectAndDecode(pixels)[0]
            if not url:
                # Decode the actual enlarged QR if the dashboard is scaled down.
                pc.locator('#scan').click()
                png=pc.locator('#bigQR').screenshot()
                pc.locator('#big [data-close]').click()
                pixels=cv2.imdecode(np.frombuffer(png,dtype=np.uint8),cv2.IMREAD_COLOR)
                url=cv2.QRCodeDetector().detectAndDecode(pixels)[0]
            assert url.startswith(remote+'/#kf='), 'Invalid QR'
            return url
        def reject(path,body,status):
            headers={'X-KeyFlow':'1','Content-Type':'application/octet-stream' if path=='/phone' else 'application/json'}
            req=urllib.request.Request(remote+path,body,headers)
            try:
                urllib.request.urlopen(req,timeout=5)
            except urllib.error.HTTPError as e:
                assert e.code==status,e.code
            else:
                raise AssertionError('Unexpected successful request')
        reject('/api/pair',b'{"pin":"000000"}',403)
        reject('/api/reconnect',b'{}',403)
        reject('/phone',bytes(56),401)
        first=qr_url()
        first_src=pc.locator('#qr').get_attribute('src')
        pc.locator('#newQr').click()
        expect(pc.locator('#qr')).not_to_have_attribute('src',first_src)
        old=qr_url()
        assert old!=first
        phone.goto(old)
        expect(pc.locator('#pairTitle')).to_have_text("Pair with Android phone?")
        expect(phone.locator('#controller')).to_be_hidden()
        expect(phone.locator('#matchCode')).to_have_text(pc.locator('#pcCode').inner_text())
        assert '#' not in phone.url
        pc.locator('#declinePhone').click()
        expect(phone.locator('#match')).to_be_hidden()
        assert not pc.locator('#revoke').is_visible()
        phone.goto(old)
        expect(phone).to_have_url(remote+'/')
        expect(phone.locator('#problem')).to_contain_text('ended')
        new=qr_url()
        assert new!=old
        with phone.expect_request(remote+'/phone') as scan:
            phone.goto(new)
        expect(pc.locator('#phoneRequest')).to_be_visible()
        reject('/phone',scan.value.post_data_buffer,401)
        expect(phone.locator('#matchCode')).to_have_text(pc.locator('#pcCode').inner_text())
        pc.locator('#acceptPhone').click()
        expect(phone.locator('#deviceCode')).to_be_visible()
        code=phone.locator('#deviceCode').inner_text().split()[-1]
        pc.locator('#settings').click()
        pc.locator('#phones summary').click()
        expect(pc.locator('#trustHint')).to_contain_text(code)
        pc.locator('#phoneName').fill('Test Pixel')
        pc.locator('#trustForm button').click()
        expect(pc.locator('#phoneList')).to_contain_text('Test Pixel')
        assert json.loads((folder/'phones.json').read_text())[0]['name']=='Test Pixel'
        pc.locator('#options [data-close]').click()
        phone.locator('#forget').click()
        expect(pc.locator('#revoke')).to_be_hidden()
        phone.goto(qr_url())
        expect(pc.locator('#pairTitle')).to_have_text("Pair with Test Pixel?")
        expect(phone.locator('#controller')).to_be_hidden()
        pc.locator('#acceptPhone').click()
        expect(pc.locator('#online')).to_have_text('Test Pixel')
        pairs = phone.locator('#pairs')
        expect(pairs).to_be_checked()
        pairs.uncheck()
        phone.locator('[data-mode=shift]').click()
        expect(pairs).to_be_hidden()
        phone.locator('[data-mode=code]').click()
        expect(pairs).not_to_be_checked()
        pairs.check()
        phone.locator('#text').fill("Sample text\t \nNext line")
        phone.locator('#clean').click()
        assert phone.locator('#text').input_value()=='Sample text\nNext line'
        phone.locator('#save').click()
        phone.locator('#saveForm .primary').click()
        phone.locator('#clear').click()
        phone.locator('#items button').first.click()
        assert phone.locator('#text').input_value().startswith('Sample')
        for width in [320,390,830,1080]:
            phone.set_viewport_size({'width':width,'height':740})
            assert phone.evaluate('document.documentElement.scrollWidth<=innerWidth'),width
        packets=[]
        phone.on("request",lambda req: packets.append(req.post_data_buffer) if req.url.endswith('/phone') else None)
        # All commands after pairing come from the phone. The Rust test binary
        # collects keystrokes in memory and checks both completed jobs.
        go=phone.locator('#go')
        expect(go).to_have_text('Start typing')
        go.click()
        expect(phone.locator('#live')).to_contain_text('Starting in')
        expect(pc.locator('dialog[open]')).to_have_count(0)
        assert packets and all(b'Sample text' not in p for p in packets)
        phone.locator('#halt').click()
        expect(phone.locator('#live')).to_have_text('Typing stopped')
        for _ in range(5):
            phone.locator('#less').click()
        expect(phone.locator('#delay')).to_have_text('0 s')
        phone.locator('[data-cps="5"]').click()
        phone.locator('#text').fill('Phone typing works')
        go.click()
        expect(go).to_have_text('Pause', timeout=2400)
        go.click()
        expect(go).to_have_text('Resume')
        expect(pc.locator('#state')).to_have_text('Paused')
        go.click()
        expect(phone.locator('#live')).to_have_text('Typing complete',timeout=9000)
        phone.locator('#text').fill('Twice')
        go.click()
        expect(phone.locator('#info')).to_contain_text('5 / 5')
        expect(phone.locator('#live')).to_have_text('Typing complete')
        expect(pc.locator('dialog[open]')).to_have_count(0)
        assert phone.evaluate("Object.keys(localStorage).every(k=>['kf:prefs','kf:browser'].includes(k)) && !JSON.stringify(localStorage).includes('Sample')")
        phone.locator('#forget').click()
        phone.locator('#login').wait_for()
        assert phone.locator('#text').input_value()==''
        assert not phone.locator('#items button').count()
        phone.goto(qr_url())
        pc.locator('#acceptPhone').click()
        expect(phone.locator('#controller')).to_be_visible()
        pc.locator('#settings').click()
        pc.locator('#phoneList button').click()
        expect(pc.locator('#phoneList button')).to_have_count(0)
        expect(phone.locator('#login')).to_be_visible()
        assert json.loads((folder/'phones.json').read_text())==[]
        pc.locator('#options [data-close]').click()
        phone.goto(qr_url())
        expect(pc.locator('#phoneRequest')).to_be_visible()
        phone.locator('#cancelScan').click()
        expect(pc.locator('#phoneRequest')).to_be_hidden()
        expect(pc.locator('#revoke')).to_be_hidden()
        if os.getenv('KEYFLOW_TEST_APK'):
            from companion import companion
            companion(b,pc,remote,folder,errors)
        pc.locator('#settings').click()
        pc.locator('#access').uncheck()
        expect(pc.locator('#local')).to_be_visible()
        expect(pc.locator('#qr')).to_be_hidden()
        pc.screenshot(path="target/qa/overview.png")
        pc.locator('#toggleTheme').click()
        pc.locator('#menu').click()
        pc.locator('#open').click()
        expect(pc.locator('#controller')).to_be_visible()
        pc.screenshot(path="target/qa/editor.png")
        pc.locator('#navHome').click()
        # Local browser PINs remain independent from phone approval.
        pc.locator('#regen').click()
        expect(pc.locator('#pin')).to_have_text(re.compile(r'^\d{6}$'))
        phone.goto(local)
        phone.locator('#digits').fill(pc.locator('#pin').inner_text())
        phone.locator('#pair button').click()
        expect(phone.locator('#controller')).to_be_visible()
        phone.locator('#forget').click()
        expect(pc.locator('#revoke')).to_be_hidden()
        assert not errors,errors
        b.close()
        print('Pair once, stop countdown, direct typing, pause, resume, repeat, disconnect and revocation passed')


if __name__=='__main__':
    mode,folder=sys.argv[1:]
    browser(Path(folder))
