from playwright.sync_api import sync_playwright
import json, os
url = os.environ.get('QUOTABAR_TEST_URL', 'http://127.0.0.1:18787')
token = os.environ.get('QUOTABAR_TEST_TOKEN', 'a' * 48)
with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=os.environ.get('BROWSER'))
    ctx = browser.new_context(viewport={'width':390,'height':844})
    ctx.add_init_script(f"localStorage.setItem('hosts', {json.dumps(json.dumps([{'url':'','token':token}]))});")
    page = ctx.new_page()
    errors=[]
    page.on('pageerror',lambda e:errors.append(str(e)))
    page.goto(url)
    page.wait_for_selector('.hero.blocked',timeout=5000)
    assert "Antigravity" in page.locator('.hero').inner_text()
    assert page.locator('article').count()==3
    page.locator("nav button").nth(1).click()
    assert page.locator('.row').count()==5
    page.locator('nav button').nth(2).click()
    assert page.locator('.grid').first.locator('button').count()==84
    page.locator('nav button').first.click()
    page.set_viewport_size({'width':1024,'height':768})
    assert page.locator('.tablet .row').first.is_visible()
    page.context.set_offline(True)
    page.reload()
    page.wait_for_selector('.hero.unknown',timeout=5000)
    assert page.locator('article').count()==3
    assert not errors,errors
    # Simulate the bundled bridge and verify opt-in, repeat reads, and cancellation.
    context=browser.new_context()
    context.add_init_script("window.Quota={sync: x=>window.pending=JSON.parse(x),widget:()=>{}}")
    native=context.new_page()
    native.goto(url)
    native.locator('#sample').click()
    native.wait_for_selector('.hero.waiting')
    native.locator('nav button').nth(1).click()
    native.locator('input').first.check()
    assert len(native.evaluate('window.pending'))==1
    native.locator('#refresh').click()
    assert len(native.evaluate('window.pending'))==1
    native.locator('input').first.uncheck()
    assert native.evaluate('window.pending')==[]
    assert native.locator('body').evaluate('(el) => el.scrollWidth <= innerWidth')
    page.context.set_offline(False)
    page.emulate_media(color_scheme='dark')
    page.locator('#refresh').click()
    page.wait_for_selector('.hero.blocked',timeout=5000)
    assert page.locator('body').evaluate('(el) => el.scrollWidth <= innerWidth')
    page.locator('.window').first.click()
    assert 'Estimated quota burn' in page.locator('body').inner_text()
    page.locator('#period').click()
    page.locator('#used').click()
    assert '24 hours' in page.locator('body').inner_text()
    assert not errors,errors
