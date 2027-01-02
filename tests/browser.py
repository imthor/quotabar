from playwright.sync_api import sync_playwright, expect
import json, os
url = os.environ.get('QUOTABAR_TEST_URL', 'http://127.0.0.1:18787')
token = os.environ.get('QUOTABAR_TEST_TOKEN', 'a' * 48)
fits = 'document.documentElement.scrollWidth <= innerWidth'
with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=os.environ.get('BROWSER'))
    ctx = browser.new_context(viewport={'width':390,'height':844})
    page = ctx.new_page()
    errors=[]
    requests=[]
    page.on('pageerror',lambda e:errors.append(str(e)))
    page.on('request',lambda r:requests.append(r.url.split('/api/v1/')[1]) if '/api/v1/' in r.url else None)
    h1 = page.locator('h1')

    # First run: a rejected token is explained and not saved.
    page.goto(url)
    expect(h1).to_have_text('Connect to QuotaBar')
    assert page.locator('#url').input_value()==url
    page.fill('#token','b'*48)
    page.click('.primary')
    expect(page.locator('#error')).to_have_text('Token rejected')
    assert page.evaluate("localStorage.getItem('hosts')") is None
    page.fill('#token',token)
    page.click('.primary')

    # Quotas asks only for the small snapshot.
    expect(h1).to_contain_text('All tools are out. Antigravity is back at')
    assert page.locator('a.row').count()==3
    assert page.locator('.cell.out').count()==4
    page.wait_for_load_state('networkidle')
    assert set(requests)=={'snapshot'},requests
    assert page.evaluate(fits)

    # A tool's history: range lives in the URL and the chart answers to the pointer.
    page.locator('a.row').first.click()
    expect(page.locator('.chart polyline')).to_have_count(2)
    page.get_by_text('24 hours').click()
    expect(page.locator('.chart polyline')).to_have_count(2)
    assert 'range=day' in page.url
    assert not any(r.startswith('history') for r in requests)
    before=page.locator('#read-1').inner_text()
    page.locator('#chart-1').hover()
    expect(page.locator('#read-1')).to_contain_text('left at')
    page.mouse.move(5,5)
    expect(page.locator('#read-1')).to_have_text(before)
    page.reload()
    expect(page.locator('.choices [aria-current]')).to_have_text('24 hours')

    # Activity: filter and day survive a reload.
    page.get_by_role('link',name='Activity').click()
    expect(h1).to_contain_text('runs in the last 12 weeks')
    assert 78<=page.locator('.cells a').count()<=84
    assert page.locator('.models li').count() >= 1
    assert 'Model not reported' in page.locator('.models').inner_text()
    page.locator('#tool').select_option(label='Codex')
    page.locator('.cells a').nth(20).click()
    page.reload()
    expect(page.locator('.hours h2')).to_have_text('By hour')
    expect(page.locator('.picked')).to_contain_text('Selected day')
    assert page.locator('#tool option:checked').inner_text()=='Codex'
    page.get_by_text('Show all days').click()
    page.locator('#range').select_option(label='1 year')
    expect(h1).to_contain_text('in the last year')
    assert page.evaluate(fits)

    # Offline keeps the last data, marked as such.
    page.set_viewport_size({'width':1024,'height':768})
    page.goto(url+'/#quotas')
    expect(page.locator('a.row')).to_have_count(3)
    ctx.set_offline(True)
    page.reload()
    expect(page.locator('.note')).to_have_text('Studio is offline')
    assert page.locator('a.row').count()==3
    page.goto(url+'/#activity')
    expect(h1).to_contain_text('runs in the last')
    ctx.set_offline(False)
    page.emulate_media(color_scheme='dark')
    page.goto(url+'/#quotas')
    page.locator('#refresh').click()
    expect(page.locator('.note')).to_have_count(0)

    # Two devices reporting the same runs count them once.
    page.goto(url+'/#activity?range=year')
    expect(h1).to_contain_text('runs in the last year')
    single=h1.inner_text()
    other='https://second.tail1.ts.net'
    def second(route):
        res=route.fetch(url=route.request.url.replace(other,url))
        route.fulfill(response=res,headers={**res.headers,'access-control-allow-origin':'*','access-control-allow-headers':'authorization'})
    ctx.route(other+'/**',lambda r:r.fulfill(status=204,headers={'access-control-allow-origin':'*','access-control-allow-headers':'authorization'}) if r.request.method=='OPTIONS' else second(r))
    page.goto(url+'/#devices')
    page.fill('#url','http://bad')
    page.fill('#token',token)
    page.click('.primary')
    expect(page.locator('#error')).to_contain_text('Enter an address like')
    page.fill('#url',other)
    page.click('.primary')
    expect(page.locator('a.row')).to_have_count(3)
    requests.clear()
    page.goto(url+'/#activity?range=year')
    page.wait_for_load_state('networkidle')
    assert requests.count('activity')==2,requests
    assert h1.inner_text()==single
    page.goto(url+'/#devices')
    page.get_by_role('button',name='Remove').nth(1).click()
    assert page.locator('.devices li').count()==1
    assert not errors,errors

    # The iPad shell's bridge: opt in, refresh without duplicates, cancel.
    context=browser.new_context()
    context.add_init_script("window.webkit={messageHandlers:{quota:{postMessage:x=>window.pending=JSON.parse(x)}}}")
    native=context.new_page()
    native.on('pageerror',lambda e:errors.append(str(e)))
    native.goto(url)
    native.locator('#sample').click()
    expect(native.locator('h1')).to_contain_text('Codex is out until')
    native.locator('a.row').first.click()
    native.locator('input').first.check()
    assert len(native.evaluate('window.pending'))==1
    native.locator('#refresh').click()
    expect(native.locator('#refresh')).to_be_enabled()
    assert len(native.evaluate('window.pending'))==1
    native.locator('input').first.uncheck()
    assert native.evaluate('window.pending')==[]
    assert not errors,errors
