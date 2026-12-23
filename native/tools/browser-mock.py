from pathlib import Path
from playwright.sync_api import sync_playwright
import time, json
root = Path.cwd()
with sync_playwright() as p:
 browser = p.chromium.launch(channel='msedge' if __import__('os').name=='nt' else None, args=['--no-sandbox','--disable-dev-shm-usage'])
 page=browser.new_page(viewport={"width":1060,"height":710},device_scale_factor=1)
 errors=[]
 page.on('pageerror',lambda err:errors.append(str(err)))
 calls=[]
 page.add_init_script("""window.__calls=[]; window.__snap={
    autoProxy:false,closeToTray:false,startMinimized:false,busy:false,warning:null,classic:true,isolated:true,
    service:{kind:'stopped',detail:'Служба остановлена'}, localEngine:{kind:'stopped',profile:null},
    selectedProfile:'general.bat',proxy:{kind:'stopped',installed:true,detail:'Готов к запуску',version:'1.0'},
    package:{path:'E:\\\\Zapret Control Center\\\\zapret',engine:'bin/winws.exe',profiles:['general.bat','general (ALT).bat'],checks:[{name:'Движок',ok:true,note:'winws.exe'}]},
    logs:[{at:1766532600,level:'info',text:'Центр управления открыт'}],
    monitor:{checkedAt:1766532600,service:'stopped',engine:'stopped',proxy:'stopped'},transitions:[{checkedAt:1766532600,service:'stopped',engine:'stopped',proxy:'stopped'}],
    legacyHistory:[],legacyBestProfile:null
 };window.__TAURI__={core:{invoke:async (n,a)=>{
    __calls.push({n,a});
    if(n==='snapshot') return structuredClone(__snap);
    if(n==='check_profiles')return [{name:'general.bat',ok:true,detail:'Читается нативным загрузчиком · 13 аргументов'},{name:'general (ALT).bat',ok:false,detail:'Неподдерживаемый путь'}];
    if(n==='preview_import')return {fileName:'C:\\\\classic\\\\settings.json',revision:'preview-test',selectedProfile:'general.bat',bestProfile:'general.bat',startMinimized:true,history:[{config:'general.bat',ok:12,total:100,checkedAt:1766532600000}]};
    if(n==='apply_import'){if(a.revision!=='preview-test')throw 'Revision mismatch';__snap.legacyHistory=[{config:'general.bat',ok:12,total:100,checkedAt:1766532600000}];__snap.legacyBestProfile='general.bat';__snap.startMinimized=true;return;}
    if(n==='preference'){__snap[a.name]=a.value;return;}
    if(n==='read_domains')return {revision:'mock',text:'example.org'};
    if(n==='save_domains')return 'Сохранено в тестовом хранилище';
    if(n==='choose_profile'){__snap.selectedProfile=a.name;return;}
    if(n==='action')return 'Готово';
    throw 'Unexpected command: '+n;
 }}};
 """)
 page.goto((root/'native/ui/index.html').as_uri())
 page.wait_for_selector('h1:text("Обзор")')
 page.locator('nav [data-page="profiles"]').click()
 page.wait_for_selector('h1:text("Профили")')
 page.get_by_role('button',name='Проверить',exact=True).click()
 page.get_by_text('Не поддержан',exact=True).wait_for()
 assert page.get_by_text('Читается',exact=True).is_visible()
 assert not any(c['n']=='action' for c in page.evaluate('__calls'))
 page.locator('nav [data-page="settings"]').click()
 page.get_by_role('button',name='Посмотреть').click()
 page.get_by_role('button',name='Импортировать',exact=True).click()
 page.locator('#modal').get_by_role('button',name='Импортировать').click()
 page.get_by_role('switch',name='Запускать центр в трее').wait_for()
 page.wait_for_function("document.querySelector('[data-pref=startMinimized]')?.getAttribute('aria-checked')==='true'")
 page.locator('nav [data-page="monitor"]').click()
 page.get_by_text('Успешных: 12',exact=True).wait_for()
 (root/'native/screens').mkdir(exist_ok=True)
 page.screenshot(path='native/screens/monitor-browser-mock.png',full_page=True)
 for width in [750,1060,1440]:
  page.set_viewport_size({"width":width,"height":710})
  assert page.evaluate('document.documentElement.scrollWidth <= innerWidth'), width
 page.locator('nav [data-page="proxy"]').click()
 sw=page.get_by_role('switch',name='Запускать Telegram-прокси вместе с центром')
 assert sw.get_attribute('aria-checked')=='false'
 sw.click()
 page.wait_for_function("document.querySelector('[data-pref=autoProxy]')?.getAttribute('aria-checked')==='true'")
 page.locator('nav [data-page="profiles"]').click()
 page.get_by_role('button',name='Редактировать').click()
 page.locator('#domains').fill('example.com\nexample.org')
 page.get_by_role('button',name='Сохранить',exact=True).click()
 page.locator('#modal').get_by_role('button',name='Сохранить').click()
 page.wait_for_function("window.__calls.some(c=>c.n==='save_domains' && c.a.revision==='mock')")
 assert not errors,errors
 print('PASS: navigation, static profile verification, import preview/apply, imported history, responsive widths, Telegram opt-in, domain editing; mock bridge only')
 browser.close()
