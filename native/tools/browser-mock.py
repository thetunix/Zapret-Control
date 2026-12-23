from pathlib import Path
from playwright.sync_api import sync_playwright
import os,json,io
from PIL import Image

root=Path.cwd()
screens=root/'native/screens'
screens.mkdir(exist_ok=True)
with sync_playwright() as p:
 browser=p.chromium.launch(channel='msedge' if os.name=='nt' else None,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 page=browser.new_page(viewport={"width":1060,"height":710},device_scale_factor=1)
 errors=[]
 page.on('pageerror',lambda err:errors.append(str(err)))
 page.add_init_script("""window.__calls=[]; window.__snap={
    autoProxy:false,closeToTray:false,startMinimized:false,backgroundEffect:'ambient',backgroundMotion:true,backgroundStrength:70,busy:false,warning:null,classic:true,isolated:true,
    service:{kind:'stopped',detail:'Установленная служба остановлена'}, localEngine:{kind:'stopped',profile:null},
    selectedProfile:'general.bat',proxy:{kind:'stopped',installed:true,detail:'Компонент установлен',version:'1.0'},
    package:{path:'E:\\\\Zapret Control Center\\\\zapret',engine:'bin/winws.exe',profiles:['general.bat','general (ALT).bat','general (ALT2).bat'],checks:[{name:'Движок',ok:true,note:'winws.exe'},{name:'Профили',ok:true,note:'3 найдено'},{name:'Каталог списков',ok:true,note:'lists'}]},
    logs:[{at:1766532600,level:'info',text:'Центр управления открыт'},{at:1766532520,level:'ok',text:'Папка пакета выбрана'}],
    monitor:{checkedAt:1766532600,service:'stopped',engine:'stopped',proxy:'stopped'},transitions:[{checkedAt:1766532600,service:'stopped',engine:'stopped',proxy:'stopped'}],
    legacyHistory:[],legacyBestProfile:null
 };window.__TAURI__={core:{invoke:async (n,a)=>{
    __calls.push({n,a});
    if(n==='snapshot') return structuredClone(__snap);
    if(n==='hide_center')return;
    if(n==='background_preference'){if(!['off','ambient','oceanic','stripe'].includes(a.effect)||a.strength<0||a.strength>100)throw 'Invalid background';__snap.backgroundEffect=a.effect;__snap.backgroundStrength=a.strength;return;}
    if(n==='check_profiles')return [{name:'general.bat',ok:true,detail:'Читается нативным загрузчиком · 13 аргументов'},{name:'general (ALT).bat',ok:false,detail:'Неподдерживаемый путь'}];
    if(n==='preview_import')return {fileName:'C:\\\\classic\\\\settings.json',revision:'preview-test',selectedProfile:'general.bat',bestProfile:'general.bat',startMinimized:true,history:[{config:'general.bat',ok:12,total:100,checkedAt:1766532600000}]};
    if(n==='apply_import'){if(a.revision!=='preview-test')throw 'Revision mismatch';__snap.legacyHistory=[{config:'general.bat',ok:12,total:100,checkedAt:1766532600000}];__snap.legacyBestProfile='general.bat';__snap.startMinimized=true;return;}
    if(n==='preference'){__snap[a.name]=a.value;return;}
    if(n==='read_domains')return {revision:'mock',text:'example.org'};
    if(n==='save_domains')return 'Сохранено в тестовом хранилище';
    if(n==='choose_profile'){__snap.selectedProfile=a.name;return;}
    if(n==='action'){
      const name=a.name;await new Promise(r=>setTimeout(r,80));
      if(name==='profileStart')__snap.localEngine={kind:'running',profile:__snap.selectedProfile};
      if(name==='profileStop')__snap.localEngine={kind:'stopped',profile:null};
      if(name==='serviceStart')__snap.service={kind:'running',detail:'Служба работает'};
      if(name==='serviceStop')__snap.service={kind:'stopped',detail:'Служба остановлена'};
      if(name==='proxyStart')__snap.proxy.kind='running';
      if(name==='proxyStop')__snap.proxy.kind='stopped';
      return 'Тестовое действие выполнено';
    }
    throw 'Unexpected command: '+n;
 }}};
 """)
 def nav(name): page.locator(f'nav [data-page="{name}"]').click()
 def wait_text(s): page.get_by_text(s,exact=True).first.wait_for()
 def button(s): return page.get_by_role('button',name=s,exact=True)
 def snapshot_file(name):
  page.locator('main').evaluate('(m)=>m.scrollTop=0')
  page.screenshot(path=str(screens/name),animations='disabled')
 def no_overflow(width):
  page.set_viewport_size({"width":width,"height":710 if width>800 else 540})
  assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'),width
  assert page.locator('main').evaluate('m=>m.scrollWidth<=m.clientWidth+1'),width
 def rect(selector):
  return page.locator(selector).evaluate("el=>{const r=el.getBoundingClientRect();return {x:r.x,y:r.y,w:r.width,h:r.height,right:r.right,bottom:r.bottom,cx:r.x+r.width/2}}")
 def aligned(a,b,name,tol=1.5):
  assert abs(a-b)<=tol,f"{name}: {a} versus {b}"
 def check_home_grid(width):
  no_overflow(width)
  c=rect('.home-config');m=rect('.home-center-stack');l=rect('.home-logs');g=rect('.home-bottom');p=rect('.power-button');q=rect('.home-quick-actions')
  aligned(c['x'],g['x'],'config outer edge')
  aligned(l['right'],g['right'],'logs outer edge')
  aligned(q['right'],g['right'],'quick actions right rail')
  aligned(p['cx'],g['cx'],'power centered on grid')
  aligned(g['y']-rect('.home-power-zone')['bottom'],40 if width>1050 else 16,'comfortable lower group spacing')
  aligned(c['w'],l['w'],'equal left/right column widths')
  aligned(c['y'],l['y'],'shared top rail')
  assert c['h']<=270 and l['h']<=160, f'oversized home groups: {c["h"]}, {l["h"]}'
  aligned(p['w'],168 if width>1050 else 144 if width<=790 else 152,'power size')
  if width>1050:
   aligned(c['w'],m['w'],'equal center column width')
   aligned(c['y'],m['y'],'center top rail')
   assert m['h']<=235, f'oversized center group: {m["h"]}'
   aligned(m['x']-c['right'],16,'grid first gap')
   aligned(l['x']-m['right'],16,'grid second gap')
  else:
   aligned(l['x']-c['right'],16,'compact gap')
   aligned(m['y']-max(c['bottom'],l['bottom']),16,'second-row gap')
   aligned(m['x'],g['x'],'compact full-width start')
   aligned(m['right'],g['right'],'compact full-width end')
  print(f"home grid {width}px: aligned columns, content heights {c['h']}/{m['h']}/{l['h']}, power {p['w']}px")
 def check_telegram_grid(width):
  no_overflow(width)
  a=rect('.tgws-hero');b=rect('.tgws-info');p=rect('.tgws-power-button')
  aligned(p['cx'],a['cx'],'telegram round button centered')
  aligned(p['w'],168 if width>1050 else 144 if width<=790 else 152,'telegram power size')
  if width>950:
   aligned(a['y'],b['y'],'telegram top rail')
   assert a['h']-p['h']<=350 and b['h']<=350, f'oversized telegram non-power content: {a["h"]-p["h"]}, {b["h"]}'
   aligned(b['x']-a['right'],16,'telegram column gap')
  else:
   aligned(a['x'],b['x'],'telegram stacked start')
   aligned(a['right'],b['right'],'telegram stacked end')
   aligned(b['y']-a['bottom'],16,'telegram stacked gap')
  print(f"telegram grid {width}px: aligned")
 def check_settings_grid(width):
  no_overflow(width)
  cards=page.locator('.settings-grid .pane').evaluate_all("els=>els.map(el=>{const r=el.getBoundingClientRect();const last=Math.max(...Array.from(el.children).map(c=>c.getBoundingClientRect().bottom));const rows=Array.from(el.querySelectorAll('.setting-row')).map(c=>c.getBoundingClientRect().height);return {x:r.x,y:r.y,w:r.width,h:r.height,right:r.right,bottom:r.bottom,tail:r.bottom-last,rows}})")
  for g in cards:
   assert g['tail']<=12, f'group stretched beyond content: {g}'
   assert all(r<=104 for r in g['rows']), f'oversized setting row: {g}'
   assert g['h']<=50+104*len(g['rows']), f'oversized group relative to controls: {g}'
  if width>1050:
   for i in range(0,len(cards)-1,2):
    a,b=cards[i:i+2]
    aligned(a['w'],b['w'],'settings equal widths')
    aligned(a['y'],b['y'],'settings row top')
    # Heights intentionally follow the number of real controls, not each other.
    aligned(b['x']-a['right'],16,'settings column gap')
  else:
   for a,b in zip(cards,cards[1:]):
    aligned(a['x'],b['x'],'settings stacked start')
    aligned(a['right'],b['right'],'settings stacked end')
    aligned(b['y']-a['bottom'],16,'settings stacked gap')
  print(f"settings grid {width}px: aligned")
 def wait_calls(name,num):
  page.wait_for_function("(x)=>__calls.filter(c=>c.n==='action'&&c.a.name===x[0]).length===x[1]",arg=[name,num])
 page.goto((root/'native/ui/index.html').as_uri())
 page.wait_for_selector('h1:text("Главная")')
 button('Запустить Zapret').wait_for()
 assert button('Запустить Zapret').is_enabled()
 assert button('Запустить службу').is_enabled()
 assert page.locator('nav button').all_text_contents()==['Главная','Тесты','Telegram Proxy','Мониторинг','Диагностика','Конструктор','Списки','Логи','Настройки'];
 assert page.evaluate("getComputedStyle(document.body,'::before').backgroundImage.includes('radial-gradient')")
 assert page.evaluate("getComputedStyle(document.body,'::before').animationName")=='zccAmbient'
 page.emulate_media(reduced_motion='reduce')
 assert page.evaluate("getComputedStyle(document.body,'::before').animationName")=='none'
 page.emulate_media(reduced_motion='no-preference')
 page.evaluate("document.documentElement.classList.add('ambient-paused')")
 assert page.evaluate("getComputedStyle(document.body,'::before').animationPlayState")=='paused'
 page.evaluate("document.documentElement.classList.remove('ambient-paused')")
 snapshot_file('01-main-stopped.png')
 assert page.locator('.home-bottom').evaluate('(m)=>m.getBoundingClientRect().bottom<=innerHeight+1'), 'Native-size home layout must fit'
 for width in [750,950,1060,1440]: check_home_grid(width)
 page.set_viewport_size({"width":1440,"height":710});snapshot_file('07-main-wide.png')
 page.set_viewport_size({"width":750,"height":540});snapshot_file('02-main-compact.png')
 page.set_viewport_size({"width":1060,"height":710})
 page.locator('#profile').select_option('general (ALT).bat')
 page.wait_for_function("__snap.selectedProfile==='general (ALT).bat'")
 button('Запустить Zapret').click()
 wait_text('Zapret запущен')
 wait_calls('profileStart',1)
 assert page.locator('#profile').is_disabled()
 nav('proxy')
 button('Включить прокси').click()
 button('Подключить Telegram').wait_for()
 wait_calls('proxyStart',1)
 assert page.locator('.tgws-power-button').get_attribute('data-act')=='proxyStop'
 assert page.locator('[data-act=proxyStop]').count()==1
 page.wait_for_timeout(3500)
 snapshot_file('08-telegram-running.png')
 nav('overview')
 page.wait_for_timeout(3500)
 snapshot_file('03-main-running.png')
 nav('proxy')
 page.locator('[data-act=proxyStop]').click()
 button('Включить прокси').wait_for()
 nav('overview')
 page.locator('.power-button').click()
 button('Запустить Zapret').wait_for()
 wait_calls('profileStop',1)
 button('Запустить службу').click()
 page.locator('.power-button[aria-label="Остановить службу"]').wait_for()
 wait_calls('serviceStart',1)
 page.locator('.power-button').click()
 page.locator('#modal').get_by_role('button',name='Отмена').click()
 assert len([c for c in page.evaluate('__calls') if c['n']=='action' and c['a']['name']=='serviceStop'])==0
 page.locator('.power-button').click()
 page.locator('#modal').get_by_role('button',name='Остановить').click()
 button('Запустить Zapret').wait_for()
 wait_calls('serviceStop',1)
 # An external process must never offer a stop command.
 page.evaluate("__snap.localEngine.kind='external'")
 nav('diagnostics')
 button('Проверить систему').click()
 page.wait_for_function("__calls.some(c=>c.n==='action'&&c.a.name==='refresh')")
 nav('overview')
 wait_text('Zapret запущен отдельно')
 assert page.locator('.power-button').is_disabled()
 assert not page.locator('[data-act=profileStop]').count()
 page.evaluate("__snap.localEngine.kind='stopped'")
 nav('diagnostics')
 button('Проверить систему').click()
 page.wait_for_timeout(200)
 nav('overview')
 button('Запустить Zapret').wait_for()
 # External proxy is visible but cannot be stopped.
 page.evaluate("__snap.proxy.kind='external'")
 nav('diagnostics');button('Проверить систему').click();page.wait_for_timeout(200)
 nav('proxy')
 assert page.locator('.tgws-power-button').is_disabled()
 assert page.locator('[data-act=proxyStop]').count()==0
 assert button('Подключить Telegram').is_enabled()
 page.evaluate("__snap.proxy.kind='stopped'")
 nav('diagnostics');button('Проверить систему').click();page.wait_for_timeout(200)
 # Explicit start only, no silent network actions.
 nav('proxy')
 sw=page.get_by_role('switch',name='Запускать Telegram-прокси вместе с центром')
 assert sw.get_attribute('aria-checked')=='false'
 sw.click()
 page.wait_for_function("document.querySelector('[data-pref=autoProxy]')?.getAttribute('aria-checked')==='true'")
 wait_calls('proxyStart',1)
 page.wait_for_timeout(3500)
 snapshot_file('04-telegram.png')
 for width in [750,1060,1440]: check_telegram_grid(width)
 page.set_viewport_size({"width":1060,"height":710})
 nav('tests')
 button('Проверить файлы').click()
 wait_text('Не поддержан')
 assert page.get_by_text('Читается',exact=True).is_visible()
 nav('lists')
 button('Редактировать').click()
 page.locator('#domains').fill('example.com\nexample.org')
 button('Сохранить').click()
 page.locator('#modal').get_by_role('button',name='Сохранить').click()
 page.wait_for_function("__calls.some(c=>c.n==='save_domains' && c.a.revision==='mock')")
 nav('settings')
 button('Посмотреть').click()
 button('Импортировать').click()
 page.locator('#modal').get_by_role('button',name='Импортировать').click()
 page.wait_for_function("document.querySelector('[data-pref=startMinimized]')?.getAttribute('aria-checked')==='true'")
 page.wait_for_timeout(3500)
 snapshot_file('05-settings.png')
 for width in [750,1060,1440]: check_settings_grid(width)
 page.set_viewport_size({"width":1060,"height":710})
 nav('monitor')
 assert page.get_by_role('cell',name='12',exact=True).is_visible()
 snapshot_file('06-monitor.png')
 for width in [750,1060,1440]: no_overflow(width)
 nav('journal')
 page.locator('#journal-filter').select_option('warn')
 wait_text('Событий пока нет.')
 page.locator('#journal-filter').select_option('all')
 assert page.get_by_text('Центр управления открыт',exact=True).is_visible()
 nav('editor')
 assert button('Открыть конструктор').is_enabled()
 nav('overview')
 page.locator('#tray').click()
 page.wait_for_function("__calls.some(c=>c.n==='hide_center')")
 page.locator('nav [data-page=tests]').focus()
 page.keyboard.press('Tab')
 assert page.evaluate("document.activeElement!==document.body")
 # Actual shader rendering, switching and persistence through the mock native bridge.
 def check_sidebar():
  sidebar=page.evaluate("getComputedStyle(document.querySelector('aside')).backgroundColor")
  active=page.evaluate("getComputedStyle(document.querySelector('nav [aria-current=page]')).backgroundColor")
  assert sidebar.startswith('rgba(') and float(sidebar.split(',')[-1].strip().rstrip(')'))<=0.2,sidebar
  assert active.startswith('rgba(') and float(active.split(',')[-1].strip().rstrip(')'))<=0.2,active
  assert page.evaluate("getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()")=='#d4c6e7'
 nav('settings')
 page.locator('#background-effect').select_option('oceanic')
 page.wait_for_function("__snap.backgroundEffect==='oceanic'&&zccBackground.getStats().ready")
 check_sidebar()
 ocean=page.evaluate("zccBackground.getStats()")
 assert ocean['usingWebGL'] and ocean['bufferWidth']*ocean['bufferHeight']<=600000
 page.locator('#background-strength').evaluate("(el)=>{el.value='85';el.dispatchEvent(new Event('input',{bubbles:true}));el.dispatchEvent(new Event('change',{bubbles:true}));}")
 page.wait_for_function("__snap.backgroundStrength===85 && zccBackground.getStats().strength===85")
 nav('overview')
 page.wait_for_timeout(3500)
 snapshot_file('10-oceanic-home.png')
 def gif_preview(name):
  images=[]
  for _ in range(13):
   png=page.screenshot(animations='allow')
   im=Image.open(io.BytesIO(png)).convert('RGB');im.thumbnail((840,560))
   images.append(im.convert('P',palette=Image.Palette.ADAPTIVE,colors=256))
   page.wait_for_timeout(180)
  images[0].save(screens/name,save_all=True,append_images=images[1:],duration=240,loop=0,disposal=2)
 before=page.evaluate("zccBackground.getStats().frames")
 gif_preview('11-oceanic-motion.gif')
 assert page.evaluate("zccBackground.getStats().frames")>before+5
 page.evaluate("zccBackground.setWindowVisible(false)")
 page.wait_for_function("!zccBackground.getStats().animated")
 paused=page.evaluate("zccBackground.getStats().frames")
 page.wait_for_timeout(300)
 assert page.evaluate("zccBackground.getStats().frames")==paused
 page.evaluate("zccBackground.setWindowVisible(true)")
 page.wait_for_function("zccBackground.getStats().frames>"+str(paused))
 page.emulate_media(reduced_motion='reduce')
 page.wait_for_function("!zccBackground.getStats().animated")
 reduced=page.evaluate("zccBackground.getStats().frames")
 page.wait_for_timeout(300)
 assert page.evaluate("zccBackground.getStats().frames")==reduced
 page.emulate_media(reduced_motion='no-preference')
 nav('settings')
 page.locator('#background-effect').select_option('stripe')
 page.wait_for_function("__snap.backgroundEffect==='stripe'&&zccBackground.getStats().ready")
 check_sidebar()
 page.wait_for_timeout(3500)
 snapshot_file('12-background-settings.png')
 nav('overview')
 snapshot_file('13-stripe-home.png')
 before=page.evaluate("zccBackground.getStats().frames")
 gif_preview('14-stripe-motion.gif')
 assert page.evaluate("zccBackground.getStats().frames")>before+5
 nav('settings')
 page.get_by_role('switch',name='Анимация фона').click()
 page.wait_for_function("__snap.backgroundMotion===false&&!zccBackground.getStats().animated")
 stopped=page.evaluate("zccBackground.getStats().frames")
 page.wait_for_timeout(300)
 assert page.evaluate("zccBackground.getStats().frames")==stopped
 page.locator('#background-effect').select_option('off')
 page.wait_for_function("__snap.backgroundEffect==='off'&&!zccBackground.getStats().usingWebGL")
 assert page.locator('#ambient-shader').count()==0
 assert page.evaluate("getComputedStyle(document.body,'::before').display")=='none'
 page.locator('#background-effect').select_option('ambient')
 page.wait_for_function("__snap.backgroundEffect==='ambient'")
 assert page.locator('#ambient-shader').count()==0
 print("PASS: Oceanic/Stripe actual WebGL, preference bridge, animation pause, reduced motion, strength, off and fallback resource retirement")
 assert not errors, errors
 print(json.dumps({"result":"PASS","checks":["classic central power control and separate Telegram tab","profile selected before start","separate Windows service control with confirmation","external process disabled","proxy autostart opt-in without start","native commands through mock only","profile diagnostics","domain editing","settings import","monitor history","journal filter","750/950/1060/1440 layouts","keyboard focus"]},ensure_ascii=False))
 browser.close()
