'use strict';
const q = (s,p=document) => p.querySelector(s);
const e = x => String(x??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const icon = (id,cl='') => '<svg aria-hidden="true" class="'+cl+'"><use href="#i-'+id+'"/></svg>';
const btn = (act,label,kind='quiet',glyph='',disabled=false) => '<button class="'+kind+'" data-act="'+act+'"'+(disabled?' disabled':'')+'>'+(glyph?icon(glyph):'')+e(label)+'</button>';
const titles={overview:'Обзор',profiles:'Профили',monitor:'Мониторинг',proxy:'Telegram',journal:'Журнал',settings:'Настройки'};
const serviceNames={missing:'Не установлена',stopped:'Остановлена',running:'Работает',pending:'Переход',denied:'Нет доступа',unknown:'Неизвестно'};
const proxyNames={missing:'Не установлен',stopped:'Остановлен',external:'Внешний процесс',running:'Работает',unknown:'Неизвестно'};
let profileChecks=null, importPreview=null;
let page='overview',state=null,working=false,composing=false,rev=null,timer=null,seq=0,activeRead=false;
const call=(command,args={})=>{if(!window.__TAURI__?.core?.invoke)throw Error('Не удалось связаться с Rust. Откройте приложение, а не HTML-файл.');return window.__TAURI__.core.invoke(command,args)};
function toast(text,err=false){q('#notice').textContent=String(text);q('#notice').className=err?'bad':'';clearTimeout(timer);timer=setTimeout(()=>q('#notice').textContent='',err?9000:3400);}
function heading(k,h,d){return '<div class="kicker">'+e(k)+'</div><h1>'+e(h)+'</h1><p class="sub">'+e(d)+'</p>';}
function section(t,body,end=''){return '<section class="section"><div class="section-title"><h2>'+e(t)+'</h2>'+end+'</div>'+body+'</section>';}
function tag(t,c=''){return '<span class="pill '+c+'">'+e(t)+'</span>';}
function row(g,t,d,p,marker,skin){return '<button class="row" data-page="'+p+'"><i class="glyph">'+icon(g)+'</i><div class="grow"><h3>'+e(t)+'</h3><small>'+e(d)+'</small></div>'+tag(marker,skin)+icon('next','arrow')+'</button>';}
const rule=(h,d,right)=>'<div class="detail"><div class="grow"><h3>'+e(h)+'</h3><p>'+e(d)+'</p></div>'+right+'</div>';
function toggle(n,on,label){return '<button class="switch" type="button" role="switch" aria-label="'+e(label)+'" aria-checked="'+!!on+'" data-pref="'+n+'"></button>'}
function logs(limit){const rows=state.logs.slice(0,limit);if(!rows.length)return '<p class="empty">Событий пока нет.</p>';return rows.map(r=>'<div class="logrow"><time class="clock">'+new Date(r.at*1000).toLocaleTimeString('ru-RU',{hour12:false})+'</time><i class="logdot '+(r.level==='ok'?'ok':r.level==='warn'?'warn':'')+'"></i><span>'+e(r.text)+'</span></div>').join('');}
function scheme(active){return '<svg class="schematic" aria-hidden="true" viewBox="0 0 165 80"><g class="muted"><path d="M2 42h24l10-17h19l10 17h19m13 0h16l10 17h24l10-17h8"/><path d="M7 68h150" stroke-dasharray="1 7"/></g><rect x="76" y="29" width="25" height="25" rx="4"/><path d="M82 42h4l2-5 4 9 2-4h3"/><g fill="'+(active?'#a5c5a6':'#b09a78')+'" stroke="none"><circle cx="26" cy="42" r="2"/><circle cx="122" cy="59" r="2"/></g></svg>'}
function proxyControl(){
 const p=state.proxy,b=working||state.busy;
 if(p.kind==='missing')return btn('proxyInstall','Установить компонент','primary','proxy',b);
 if(p.kind==='stopped')return btn('proxyStart','Включить прокси','primary','play',b);
 if(p.kind==='running')return btn('proxyStop','Остановить','quiet','stop',b);
 return '';
}
function overview(){
 const s=state.service,p=state.proxy,k=state.package;
 const serviceAction=s.kind==='running'?btn('serviceStop','Остановить службу','quiet','stop',working):s.kind==='stopped'?btn('serviceStart','Запустить службу','primary','play',working):'<button class="quiet" data-page="profiles">'+icon('profiles')+'Открыть профили</button>';
 return heading('РАБОЧАЯ ОБЛАСТЬ','Обзор','Служба Windows, локальный пакет и прокси на одном экране.')+
 '<div class="hero"><div><p class="eyebrow">Служба Zapret</p><h2>'+e(serviceNames[s.kind])+'</h2><p>'+e(s.detail)+'</p><div class="actions">'+serviceAction+'</div></div>'+scheme(s.kind==='running')+'</div>'+
 section('Компоненты','<div class="table">'+row('engine','Пакет Zapret',k.engine||'Движок и профили конфигурации','profiles',k.engine?'Найден':'Не выбран',k.engine?'good':'')+row('proxy','Telegram Proxy',p.detail,'proxy',proxyNames[p.kind],p.kind==='running'?'good':'')+row('profiles','Профили запуска',k.path||'Локальные файлы пакета','profiles',String(k.profiles.length))+'</div>')+
 section('Последние события',logs(3),'<button class="ghost" data-page="journal">Весь журнал '+icon('next')+'</button>');
}
function proxyPage(){const p=state.proxy,b=working||state.busy;return heading('КОМПОНЕНТ','Telegram Proxy','Локальный TG WS Proxy для Telegram Desktop. Системный прокси не меняется.')+
 '<div class="hero"><div><p class="eyebrow">Flowseal / TG WS Proxy</p><h2>'+e(proxyNames[p.kind])+'</h2><p>'+e(p.detail)+'</p><div class="actions">'+proxyControl()+((p.kind==='running'||p.kind==='external')?btn('telegram','Подключить Telegram','quiet','link',b):'')+'</div></div>'+icon('proxy','schematic')+'</div>'+
 section('Запуск',rule('Запускать вместе с центром','При следующем открытии центра запустить уже установленный прокси. Второй экземпляр не создаётся.',toggle('autoProxy',state.autoProxy,'Запускать Telegram-прокси вместе с центром'))+
 rule('При выходе','Центр останавливает только свой процесс. При сворачивании в трей он продолжает работать.',''))+
 section('Установка и версия',rule('Официальная сборка',p.version?'Установлена версия '+p.version:'Windows x64 · файл проверяется по SHA-256',btn('proxyRelease','Релизы','quiet','link'))+
 (p.installed?rule('Обновить компонент','Только по запросу и при остановленном прокси.',btn('proxyInstall','Обновить','quiet','refresh',p.kind!=='stopped'||b)):''));}
function profiles(){const p=state.package,live=state.localEngine;const label=live.kind==='running'?'Запущен этим центром':live.kind==='external'?'Запущен отдельно':live.kind==='unknown'?'Неизвестно':'Остановлен';
 const checks=p.checks.map(c=>rule(c.name,c.note,tag(c.ok?'Готово':'Не найдено',c.ok?'good':'warn'))).join('');
 return heading('ЛОКАЛЬНЫЙ ПАКЕТ','Профили','Проверка состава пакета и пользовательского списка. Открытие страницы ничего не запускает.')+
 '<div class="detail"><div class="grow"><h3>Папка пакета</h3><p class="code">'+e(p.path||'Папка пока не выбрана')+'</p></div>'+btn('choosePackage',p.path?'Изменить':'Выбрать папку','quiet','folder')+'</div>'+
 section('Состав пакета',checks||'<p class="empty">Выберите папку с service.bat и профилями general*.bat.</p>')+
 section('Локальный запуск',p.profiles.length?'<div class="detail"><div class="grow"><h3>'+e(label)+'</h3><p>'+e(live.profile||'Запуск напрямую, без изменения службы Windows.')+'</p></div>'+(live.kind==='running'?btn('profileStop','Остановить','quiet','stop'):btn('profileStart','Запустить','primary','play',live.kind!=='stopped'||!p.engine||!['missing','stopped'].includes(state.service.kind)))+'</div><label class="picker">Профиль<select id="profile">'+p.profiles.map(n=>'<option '+(state.selectedProfile===n?'selected':'')+'>'+e(n)+'</option>').join('')+'</select></label>':'<p class="empty">Профили пока не обнаружены.</p>')+
 section('Пользовательские домены','<div class="detail"><div class="grow"><h3>list-general-user.txt</h3><p>Перед записью сохраняется резервная копия.</p></div>'+btn('readList','Редактировать','quiet','log',!p.path)+'</div><div class="entry" hidden><label for="domains" class="help">Один домен на строку. Комментарии начинаются с #.</label><textarea id="domains" spellcheck="false"></textarea><div class="actions">'+btn('saveList','Сохранить','primary')+btn('cancelList','Отмена','quiet')+'</div></div>')+
 section('Совместимость профилей',rule('Проверить файлы','Статическая проверка загрузчиком Rust. Движок не запускается, доступность сети не проверяется.',btn('checkProfiles','Проверить','quiet','check',!p.path))+(!profileChecks?'':profileChecks.map(x=>rule(x.name,x.detail,tag(x.ok?'Читается':'Не поддержан',x.ok?'good':'warn'))).join('')))+
 section('Расширенное управление',rule('Классический центр','Установка службы, конструктор и сетевые испытания стратегий пока доступны только здесь.',state.classic?btn('classic','Открыть','quiet','link'):btn('chooseClassic','Указать EXE','quiet','folder')));
}
function settings(){return heading('ПРИЛОЖЕНИЕ','Настройки','Параметры этой версии хранятся отдельно от классического центра.')+
 section('Поведение',rule('Запускать центр в трее','После запуска окно скрыто, значок доступен в области уведомлений.',toggle('startMinimized',state.startMinimized,'Запускать центр в трее'))+rule('Сворачивать в трей при закрытии','Чтобы полностью завершить центр, выберите «Выйти» в меню значка.',toggle('closeToTray',state.closeToTray,'Сворачивать в трей при закрытии'))+rule('Telegram-прокси при запуске','Не добавляет центр в автозагрузку Windows.',toggle('autoProxy',state.autoProxy,'Запускать Telegram-прокси при открытии центра')))+
 section('Совместимость',rule('Классический Zapret Control Center',state.classic?'Обнаружена установленная версия. Можно импортировать выбранный профиль и историю предыдущих проверок. Классические файлы не изменяются.':'Укажите установленную версию для расширенных функций.',btn('chooseClassic',state.classic?'Изменить':'Указать EXE','quiet','folder'))+
 (state.classic?rule('Расширенные функции','Служба, тесты стратегий, конструктор, обновление пакета и резервные копии.',btn('classic','Открыть','quiet','link')):''))+
 section('Импорт настроек',rule('Классический профиль','Перенос выбранной стратегии, состояния запуска окна и истории тестов. Автозапуск прокси и движка не импортируются.',btn('previewImport','Посмотреть','quiet','log'))+(importPreview?'<div class="import-preview"><p class="code">'+e(importPreview.fileName)+'</p>'+rule('Выбранный профиль',importPreview.selectedProfile||'Не указан','')+rule('История тестов',String(importPreview.history.length),'')+rule('Запускать в трее',importPreview.startMinimized?'Да':'Нет','')+'<div class="actions">'+btn('applyImport','Импортировать','primary')+btn('cancelImport','Отмена','quiet')+'</div></div>':''))+
 section('О приложении',rule('Zapret Control Center','Rust · Windows WebView2 · 0.4.0-alpha.2',btn('release','GitHub','quiet','link'))+rule('Завершить центр','Запущенные этим центром процессы будут остановлены.',btn('quit','Выйти','quiet','stop')));}
const engineNames={stopped:'Остановлен',running:'Запущен этим центром',external:'Внешний процесс',unknown:'Неизвестно'};
function when(t,ms=false){return t?new Date(ms?t:t*1000).toLocaleString('ru-RU'):'—';}
function monitorPage(){
 const m=state.monitor, rows=state.transitions||[], history=state.legacyHistory||[];
 return heading('ДИАГНОСТИКА','Мониторинг','Наблюдает состояние Windows и процессов, также в трее. Не отправляет сетевой трафик.')+
 section('Локальное состояние',rule('Служба Windows',state.service.detail,tag(serviceNames[state.service.kind],state.service.kind==='running'?'good':''))+rule('Локальный движок',state.localEngine.profile||'Состояние процесса',tag(engineNames[state.localEngine.kind],state.localEngine.kind==='running'?'good':''))+rule('Telegram Proxy',state.proxy.detail,tag(proxyNames[state.proxy.kind],state.proxy.kind==='running'?'good':''))+rule('Последняя проверка',when(m?.checkedAt),tag('Только локально')))+
 section('Изменения с момента запуска',rows.length?rows.map(r=>rule(when(r.checkedAt),'Служба: '+serviceNames[r.service]+' · Профиль: '+engineNames[r.engine]+' · Прокси: '+proxyNames[r.proxy],'')).join(''):'<p class="empty">Событий пока нет.</p>')+
 section('История классических тестов',history.length?'<p class="help">Архив результатов, не подтверждение текущей доступности сети. Лучший в старых тестах: '+e(state.legacyBestProfile||'Не выбран')+'</p>'+history.map(h=>rule(h.config,when(h.checkedAt,true),tag('Успешных: '+h.ok))).join(''):'<p class="empty">Импортируйте историю в настройках. Сетевые тесты ещё не перенесены в Rust.</p>');
}
function render(){
 if(!state)return;
 q('#crumb').textContent=titles[page];document.querySelectorAll('nav [data-page]').forEach(n=>{if(n.dataset.page===page)n.setAttribute('aria-current','page');else n.removeAttribute('aria-current')});
 const warn=[state.warning,state.isolated?'Изолированный просмотр: реальные процессы и сеть не изменяются.':''].filter(Boolean).join(' ');
 if(q('#live').textContent!==warn)q('#live').textContent=warn;
 if(composing&&page==='profiles')return;
 const prev=document.activeElement,k=prev?.dataset?.act??prev?.dataset?.pref;
 if(prev?.tagName==='SELECT'&&!working)return;
 const el=q('#view');el.innerHTML=({overview,profiles,monitor:monitorPage,proxy:proxyPage,settings,journal:()=>heading('ДИАГНОСТИКА','Журнал','Последние 160 событий центра. Ключи Telegram и ссылки подключения не записываются.')+section('События',logs(160))}[page])();
 if(k){const n=[...el.querySelectorAll('[data-act],[data-pref]')].find(x=>(x.dataset.act??x.dataset.pref)===k);if(n)n.focus({preventScroll:true});}
}
async function refresh(){const id=++seq;try{const next=await call('snapshot');if(id!==seq)return;state=next;render();}catch(err){if(!state)q('#live').textContent=String(err);else toast(err,true);}}
function confirmBox(title,body,ok){const d=q('#modal');q('#modal-title').textContent=title;q('#modal-body').textContent=body;q('#modal-ok').textContent=ok;return new Promise(resolve=>{d.addEventListener('close',()=>resolve(d.returnValue==='ok'),{once:true});d.returnValue='cancel';d.showModal();});}
async function action(n){
 if(working||activeRead)return;
 if(n==='cancelImport'){importPreview=null;render();return;}
 if(n==='previewImport'||n==='checkProfiles'){working=true;try{if(n==='previewImport'){importPreview=await call('preview_import');if(!importPreview)toast('Классические настройки не найдены',true);}else{profileChecks=await call('check_profiles');toast('Проверка файлов завершена');}}catch(x){toast(x,true)}finally{working=false;await refresh();}return;}
 if(n==='applyImport'){if(!importPreview||!await confirmBox('Импортировать настройки?','Текущие параметры Rust сохранятся в резервной копии. Старый центр и автоматизация не изменятся.','Импортировать'))return;working=true;try{await call('apply_import',{revision:importPreview.revision});importPreview=null;toast('Импорт завершён');}catch(x){toast(x,true)}finally{working=false;await refresh();}return;}
 if(n==='cancelList'){composing=false;rev=null;render();return;}
 if(n==='readList'){activeRead=true;try{const d=await call('read_domains');composing=true;rev=d.revision;const area=q('.entry');if(area){area.hidden=false;q('#domains').value=d.text;q('#domains').focus();}}catch(x){toast(x,true)}finally{activeRead=false;}return;}
 const asks={quit:['Завершить центр?','Центр остановит только собственные процессы и выйдет. Системная служба и внешние процессы останутся как есть.','Выйти'],proxyInstall:['Установить компонент?','Скачать официальный исполняемый файл Flowseal и проверить SHA-256. Установка сама по себе не запускает прокси.','Установить'],profileStart:['Запустить локальный профиль?','Запустится движок из выбранного пакета. Служба Windows и профиль в ней не изменятся.','Запустить'],serviceStop:['Остановить службу?','Это прервёт работу службы zapret до следующего запуска.','Остановить'],saveList:['Сохранить список?','Старые строки будут сохранены в резервной копии.','Сохранить']};
 if(asks[n]&&!await confirmBox(...asks[n]))return;working=true;
 try{if(n==='quit'){await call('quit_center');return;}const msg=n==='saveList'?await call('save_domains',{text:q('#domains').value,revision:rev}):await call('action',{name:n});if(n==='saveList'){composing=false;rev=null;}if(n==='choosePackage'||n==='refresh')profileChecks=null;toast(msg);}catch(x){toast(String(x),true);}finally{working=false;await refresh();}
}
document.addEventListener('change',async ev=>{if(ev.target.id==='profile'){try{await call('choose_profile',{name:ev.target.value});toast('Выбран профиль для следующего запуска');}catch(x){toast(x,true)}await refresh();}});
document.addEventListener('click',async ev=>{
const b=ev.target.closest('button');if(!b||b.disabled)return;
if(b.dataset.page){const want=b.dataset.page;if(!titles[want]||want===page)return;if(composing&&!await confirmBox('Закрыть редактор?','Несохранённые изменения не попадут в файл.','Закрыть'))return;composing=false;rev=null;page=want;q('main').scrollTop=0;render();return;}
if(b.dataset.pref){if(working)return;working=true;const name=b.dataset.pref,val=b.getAttribute('aria-checked')!=='true';try{await call('preference',{name,value:val});toast('Настройка сохранена');}catch(x){toast(x,true)}finally{working=false;await refresh();}return;}
if(b.dataset.act)await action(b.dataset.act);
});
refresh();setInterval(()=>{if(!document.hidden&&!working&&!composing&&!activeRead&&!q('#modal').open)refresh()},8000);document.addEventListener('visibilitychange',()=>{if(!document.hidden&&!working&&!composing)refresh()});
