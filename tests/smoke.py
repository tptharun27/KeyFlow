"""Driven by the test-only Rust fixture. No system certificate store changes."""
from pathlib import Path
import os
import sys
import json
import urllib.request
import ipaddress
import ssl
import re
import datetime


def certificate(folder):
    from cryptography import x509
    from cryptography.hazmat.primitives import hashes, serialization
    from cryptography.hazmat.primitives.asymmetric import ec
    key = ec.generate_private_key(ec.SECP256R1())
    name = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, "KeyFlow test")])
    now = datetime.datetime.now(datetime.timezone.utc)
    cert = (x509.CertificateBuilder().subject_name(name).issuer_name(name)
            .public_key(key.public_key()).serial_number(x509.random_serial_number())
            .not_valid_before(now - datetime.timedelta(minutes=5))
            .not_valid_after(now + datetime.timedelta(hours=1))
            .add_extension(x509.SubjectAlternativeName([x509.IPAddress(ipaddress.ip_address("127.0.0.1"))]), critical=False)
            .add_extension(x509.BasicConstraints(ca=True, path_length=0), critical=True)
            .sign(key, hashes.SHA256()))
    (folder / "cert.pem").write_bytes(cert.public_bytes(serialization.Encoding.PEM))
    (folder / "key.pem").write_bytes(key.private_bytes(
        serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8,
        serialization.NoEncryption()))


def browser(folder):
    from playwright.sync_api import sync_playwright, expect
    local = 'http://127.0.0.1:' + os.environ.pop('TEST_LOCAL')
    remote = 'https://127.0.0.1:' + os.environ.pop('TEST_HTTPS')
    desktop = os.environ.pop('TEST_DESKTOP')
    ctx = ssl.create_default_context(cafile=str(folder/'cert.pem'))
    ctx.minimum_version = ssl.TLSVersion.TLSv1_2
    with urllib.request.urlopen(remote+'/',context=ctx,timeout=5) as r:
        assert 'max-age=' in r.headers['Strict-Transport-Security']
        assert r.status == 200
    print("Verified HTTPS with a test-only trust anchor and IP SAN")
    with sync_playwright() as pw:
        b = pw.chromium.launch(channel="msedge", headless=True)
        errors=[]
        pc = b.new_page(viewport={'width':1060,'height':740})
        # The remote test listener has a disposable certificate verified above.
        phone = b.new_page(viewport={'width':360,'height':780},ignore_https_errors=True)
        for page in (pc,phone):
            page.set_default_timeout(6000)
            page.on('pageerror',lambda e:errors.append(str(e)))
        pc.add_init_script("window.desktopToken="+json.dumps(desktop))
        pc.goto(local)
        pc.locator('#regen').click()
        expect(pc.locator('#pin')).to_have_text(re.compile(r'^\d{6}$'))
        code=pc.locator('#pin').inner_text()
        qr=urllib.request.Request(local+'/api/qr',b'{}',{'Content-Type':'application/json','X-KeyFlow':'1','X-Desktop':desktop})
        with urllib.request.urlopen(qr,timeout=5) as r:
            assert b'<svg' in r.read()
        def post(op,data,token=''):
            h={'Content-Type':'application/json','X-KeyFlow':'1'}
            if token:h['Authorization']='Bearer '+token
            req=urllib.request.Request(remote+'/api/'+op,json.dumps(data).encode(),h)
            with urllib.request.urlopen(req, context=ctx,timeout=5) as r:
                return json.load(r)
        token=post('pair',{'pin':code})['token']
        post('disconnect',{},token)
        expect(pc.locator('#pin')).to_have_text("—")
        expect(pc.locator('#revoke')).to_be_hidden()
        pc.locator('#regen').click()
        expect(pc.locator('#pin')).to_have_text(re.compile(r'^\d{6}$'))
        phone.goto(remote)
        phone.locator('#digits').fill(pc.locator('#pin').inner_text())
        phone.locator('#pair button').click()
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
        phone.reload()
        with phone.expect_request(remote+'/api/reconnect') as signed:
            phone.locator('#reconnect').click()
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
        phone.locator('#go').click()
        pc.locator('#approve:enabled').wait_for()
        assert pc.locator('#preview').text_content()=='Sample text\nNext line'
        expect(pc.locator('#description')).to_contain_text('Clears text after the cursor')
        pc.locator('#deny').click()
        pc.locator('#approval').wait_for(state='hidden')
        assert phone.evaluate("Object.keys(localStorage).every(k=>k==='kf:prefs') && !JSON.stringify(localStorage).includes('Sample')")
        phone.locator('#forget').click()
        phone.locator('#login').wait_for()
        assert phone.locator('#text').input_value()==''
        assert not phone.locator('#items button').count()
        try:
            post('reconnect',signed.value.post_data_json)
        except urllib.error.HTTPError as err:
            assert err.code==401
        else:
            raise AssertionError("A consumed proof was accepted twice")
        phone.locator('#reconnect').click()
        expect(phone.locator('#controller')).to_be_visible()
        pc.locator('#settings').click()
        pc.locator('#phoneList button').click()
        expect(pc.locator('#phoneList button')).to_have_count(0)
        expect(phone.locator('#login')).to_be_visible()
        phone.locator('#reconnect').click()
        expect(phone.locator('#problem')).to_contain_text("could not reconnect")
        assert json.loads((folder/'phones.json').read_text())==[]
        assert not errors,errors
        b.close()
        print('Pairing, enrollment, signed reconnect, approval, responsive UI and revocation passed')


if __name__=='__main__':
    mode,folder=sys.argv[1:]
    {'certificate':certificate,'browser':browser}[mode](Path(folder))
