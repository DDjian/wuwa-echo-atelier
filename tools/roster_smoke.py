"""After npm run build: run with Playwright Chromium. No service, game or credentials required."""

import os
from playwright.sync_api import sync_playwright
from pathlib import Path
import json

j = json.loads(Path("data/baseline.json").read_bytes())
data = {k: j[k] for k in ["roles", "sets", "revision"]}
data["builtin"] = j["revision"]
data["patch"] = dict(
    branches={},
    star={i: True for i in (1210,1211,1213,1109,1312,1513)},
    pin={},
    targets={},
    energy={},
    offsets=[[0, 0], [0, 0]],
    updates=dict(repo="", branch="main", proxies=[]),
)
data["tiers"] = {
    k: [10, 20]
    for k in "暴击 暴击伤害 小攻击 小防御 小生命 共鸣效率 解放伤害 普攻伤害".split()
}
data["hotkey"] = dict(
    state="active",
    revision=1,
    binding=dict(alt=True, ctrl=False, shift=False, code="KeyE"),
)
# Offline fixture: never read pairing state or write to the game directory.
rows = []
for key, role in j["roles"].items():
    if role["releaseOrder"] < 24 or key == "1513":
        continue
    row = dict(roleId=int(key), roleName=role["name"])
    if role.get("branches"):
        a, b = [v["id"] for v in role["branches"]]
        row.update(snapshotBranch=a, effectiveBranch=a,
                   previews={a: dict(score=77.78), b: dict(score=87.97)})
        if key == '1109':
            row['previews'][a]['echoes'] = [30.5, 24, 19, 22, 12]
            row['previews'][b]['echoes'] = [32.5, 18, 19, 22, 12]
    rows.append(row)
data["fixture"] = dict(paired=True, roles=rows, root="https://atelier.test", mtime=1798441200000)
shots = os.getenv("SHOT_DIR")
with sync_playwright() as pw:
    b = pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"))
    p = b.new_page()
    p.set_default_timeout(2500)
    errors = []
    p.on("pageerror", lambda e: errors.append(str(e)))
    p.on("console", lambda e: errors.append(e.text) if e.type == "error" else None)
    p.route(
        "http://atelier.test/**",
        lambda r: r.fulfill(
            path="dist/" + (r.request.url.split("test/")[1] or "index.html")
        ),
    )
    p.add_init_script(
        "const c="
        + json.dumps(data)
        + "; const builds="
        + json.dumps(j["builds"])
        + """;const idx={builds:{},roles:{},sets:{}};for(const b of builds){idx.builds[b.id]=b;(idx.roles[b.roleId]??=[]).push(b.id);for(const i of b.parts)(idx.sets[i]??=[]).push(b.id)}
 window.calls=[];window.ev={};window.cb=[];window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'}},transformCallback:f=>cb.push(f)-1,invoke:async(k,a)=>{calls.push([k,a]);if(k==='plugin:event|listen'){ev[a.event]=cb[a.handler];return 1}if(k==='catalog')return c;if(k==='panel')return c.fixture;if(k==='compare')return {role:'爱弥斯',name:'',options:[]};if(k==='render')return [{},null,idx,[]];if(k==='live_status')return ['等待识别',1210];if(k==='set_picker_hotkey'){if(window.fail)throw {message:'占用',current:c.hotkey};return c.hotkey={...c.hotkey,binding:a.binding,revision:2}}}}"""
    )
    p.goto("http://atelier.test/")
    p.wait_for_selector("nav")
    p.evaluate("document.fonts.ready")
    print("font", p.evaluate('document.fonts.check("14px EchoRounded")'))
    def click(t):
        p.get_by_text(t, exact=True).first.click()

    def check():
        overflow = p.evaluate('''[...document.querySelectorAll('main,section,nav,ul,aside,.line,.row,dialog,.name,.favorite,.versions button,.branch button,.live button')].filter(e=>e.clientWidth&&e.scrollWidth>e.clientWidth+1).map(e=>[e.tagName,e.className,e.scrollWidth,e.clientWidth,e.textContent.slice(0,20)])''')
        assert not overflow, overflow
        assert p.evaluate('''[...document.querySelectorAll('nav>button, .live button')].every((e,i,els)=>{
          const r=e.getBoundingClientRect(), n=document.querySelector('nav').getBoundingClientRect();
          return (!i || els[i-1].getBoundingClientRect().right<=r.left) && r.right<=innerWidth && Math.abs(r.top+r.height/2-n.top-n.height/2)<2
        }) && document.querySelector('[role=switch] i').offsetWidth===44''')

    def shot(name):
        check()
        if shots:
            p.screenshot(path=str(Path(shots) / (name + '.png')), animations='disabled')

    def blank(where, name):
        card = p.locator(where + ' .role-row').filter(has_text=name).first
        card.scroll_into_view_if_needed()
        assert card.bounding_box()['height'] == 52
        card.click(position={'x': 9, 'y': 44})

    p.wait_for_selector('section article')
    assert p.locator('nav>button').all_inner_texts() == ['角色','套装','面板同步','设置与更新']
    assert p.locator('section h1').inner_text() == '爱弥斯'
    if os.getenv('POLISH_ONLY'):
        p.set_viewport_size(dict(width=1010,height=760))
        grades = ['A - 150','S - 175','SS - 200','SSS - 225']
        assert p.locator('section select option').all_inner_texts()==grades
        assert p.locator('section select').input_value()=='S'
        assert p.locator('aside h2').inner_text()=='收藏'
        def centered(where):
            assert p.locator(where+' .name').evaluate_all("""els => els.every(e=>{
                const r=e.parentNode.getBoundingClientRect(), range=document.createRange();
                range.selectNodeContents(e); const t=range.getBoundingClientRect();
                return Math.abs(r.left+r.right-t.left-t.right)<2 && Math.abs(r.top+r.bottom-t.top-t.bottom)<5;
            })""")
        centered('aside')
        shot('roles-1010')
        card=p.locator('aside .role-row').filter(has_text='莫宁')
        star=card.locator('.star')
        assert star.evaluate('e=>getComputedStyle(e).opacity')=='0'
        card.hover()
        star.click()
        p.get_by_label('移出收藏 莫宁').click()
        assert not p.get_by_label('移出收藏 莫宁').count()
        blank('aside','莫宁')
        energy=p.locator('section input[type=number]')
        assert energy.input_value()=='260'
        energy.fill('247');energy.blur()
        p.get_by_text('自定目标',exact=True).wait_for()
        click('恢复默认')
        assert energy.input_value()=='260'
        p.get_by_text('攻略推荐',exact=True).wait_for()
        p.mouse.move(0,0)
        shot('mornye-1010')
        p.set_viewport_size(dict(width=840,height=660))
        rover=p.locator('aside .role-row').filter(has_text='漂泊者·导电')
        rover.hover();rover.locator('.star').click()
        check()
        p.get_by_label('移出收藏 漂泊者·导电').click()
        p.set_viewport_size(dict(width=1010,height=760))
        p.locator('nav .auto-badge button').click()
        p.locator('dialog .grid-tools button').last.click()
        p.mouse.move(0,0)
        centered('dialog')
        shot('picker-1010')
        p.keyboard.press('Escape')
        click('设置与更新')
        goal=p.locator('select').filter(has_text='S - 175').first
        assert goal.locator('option').all_inner_texts()==grades
        goal.select_option('SS')
        click('角色')
        assert p.locator('section select').input_value()=='SS'
        assert not errors,errors
        print('centered grid + picker, star/remove, Mornye 260 reset, effective grades PASS')
        b.close()
        raise SystemExit(0)
    if os.getenv('ROVER_ONLY'):
        for w,h in [(840,660),(1280,800),(1010,760)]:
            p.set_viewport_size(dict(width=w,height=h))
            shot(f'roles-{w}')
        blank('aside','达妮娅')
        shot('daniya-1010')
        p.locator('aside .grid-tools button').last.click()
        for prefix in ['aside','dialog']:
            if prefix=='dialog':
                p.locator('nav .auto-badge button').click()
                p.locator('dialog .grid-tools button').last.click()
            names=p.locator(prefix+' .name').all_inner_texts()
            assert len(names)==len(set(names))==63
            assert '63' in p.locator(prefix+' .role-count').inner_text()
            if prefix=='dialog': shot('picker-1010')
            star=p.locator(prefix+' .role-row').filter(has_text='漂泊者·导电').locator('.star')
            star.click()
            assert p.locator(prefix+' .favorite').filter(has_text='漂泊者·导电').count()==1
            star.click()
            assert p.locator(prefix+' .favorite').filter(has_text='漂泊者·导电').count()==0
        blank('dialog','爱弥斯')
        p.locator('.lock-badge button').first.click()
        shot('picker-locked-1010')
        assert not errors,errors
        print('Rover grid + picker 63 unique names; paired stars on/off PASS')
        b.close()
        raise SystemExit(0)
    if os.getenv('BRANCH_ONLY'):
        p.set_viewport_size(dict(width=1280,height=800))
        shot('roles-1280')
        p.set_viewport_size(dict(width=840,height=660))
        p.locator('.favorites').get_by_text('洛瑟菈',exact=True).click()
        for idx, slot in [(1,'32.50'),(0,'30.50')]:
            p.locator('.branch button').nth(idx).click()
            assert slot in p.locator('.branch').inner_text()
            check()
        shot('luosela-840')
        assert not errors, errors
        print('1109 per-slot branch swap and restore passed')
        b.close()
        raise SystemExit(0)
    for w,h in [(840,660),(1280,800),(1010,760)]:
        p.set_viewport_size(dict(width=w,height=h))
        shot(f'roles-{w}')
        p.get_by_label('锁定 爱弥斯', exact=True).click()
        check()
        p.get_by_label('恢复自动推荐', exact=True).click()
    p.evaluate('calls.length=0')
    blank('aside', '安娜')
    assert p.locator('section h1').inner_text() == '安娜'
    blank('aside', '达妮娅')
    text = p.locator('section').inner_text()
    assert '剪心辑梦之影' in text and '斑驳粉饰之沫' in text and '奔狼' not in text
    shot('daniya-1010')
    click('套装')
    shot('sets-1010')
    p.locator('.set').first.click()
    p.locator('article button').first.click()
    assert not p.evaluate('calls.some(x=>x[0]==="render")')
    print('browse render=0')
    for label, filename in [('面板同步','sync'),('设置与更新','settings')]:
        click(label)
        shot(filename+'-1010')
        click('手工验算 ↗')
        check()
        click('‹ 返回')
        assert p.locator('nav [aria-current]').inner_text() == label
    click('角色')
    p.locator('.favorites').get_by_text('爱弥斯',exact=True).click()
    field = p.locator('section input')
    field.fill('112.25')
    field.blur()
    click('恢复默认')
    assert field.input_value() == '120'
    def branches(selector):
        box = p.locator(selector+' .branch')
        assert box.locator('button').count()==2
        for idx, score, key in [(1,'87.97','1210:聚爆'),(0,'77.78',None)]:
            box.locator('button').nth(idx).click()
            assert score in box.inner_text()
            p.wait_for_function('k=>(calls.filter(x=>x[0]==="render").at(-1)[1].patch.branches[1210]??null)===k',arg=key)
            assert box.locator('button').nth(idx).get_attribute('aria-pressed')=='true'
    branches('section')
    p.wait_for_function('calls.some(x=>x[0]==="live_status")')
    p.evaluate('ev.picker({payload:true})')
    p.wait_for_selector('dialog .branch')
    branches('dialog')
    assert p.locator('dialog .auto-badge').count() == 1
    p.locator('dialog .grid-tools button').last.click()
    names = p.locator('dialog .name').all_inner_texts()
    assert len(names) == len(set(names)) == 63
    shot('picker-1010')
    p.locator('dialog .star').first.click()
    assert not p.locator('.lock-badge').count()
    blank('dialog','爱弥斯')
    assert '爱弥斯' in p.locator('.lock-badge').inner_text()
    p.locator('.lock-badge button').first.click()
    shot('picker-locked-1010')
    p.locator('dialog .primary').click()
    assert not p.locator('.lock-badge').count()
    for action in ['escape','toggle','select','unlock']:
        p.evaluate('ev.picker({payload:true})')
        p.wait_for_selector('dialog')
        if action=='escape': p.locator('dialog input').press('Escape')
        if action=='toggle': p.evaluate('ev.picker({payload:false})')
        if action=='select': p.locator('dialog .favorites button').first.click()
        if action=='unlock': p.locator('dialog .primary').click()
        p.wait_for_selector('dialog',state='detached')
    assert p.evaluate('calls.filter(x=>x[0]==="dismiss").length')==5
    click('自动推荐 ▾')
    p.locator('dialog input').press('ArrowDown')
    p.locator('dialog input').fill('KTX')
    p.locator('dialog input').press('Enter')
    assert '卡提' in p.locator('.lock-badge').inner_text()
    click('手工验算 ↗')
    p.locator('[aria-label="验算角色"]').click()
    p.locator('dialog input').fill('1109')
    p.locator('dialog input').press('Enter')
    p.wait_for_function('calls.filter(x=>x[0]==="render").at(-1)[1].item.role===1109')
    assert p.evaluate('calls.filter(x=>x[0]==="render").at(-1)[1].lockedRoleId')==1409
    assert not errors, errors
    print('3 viewports, blank clicks x3, favorite lock, branch score + IPC x4, manual isolation, dismiss x5 PASS')
