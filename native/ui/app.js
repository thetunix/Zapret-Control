'use strict';
const q=(s,p=document)=>p.querySelector(s);
const e=x=>String(x??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const glyph=(id,cl='')=>'<svg aria-hidden="true" focusable="false" class="'+cl+'"><use href="#i-'+id+'"/></svg>';
const btn=(act,label,kind='quiet',ico='',disabled=false)=>'<button type="button" class="'+kind+'" data-act="'+act+'"'+(disabled?' disabled':'')+'>'+(ico?glyph(ico):'')+e(label)+'</button>';
const go=(page,label,kind='text-button',ico='next')=>'<button type="button" class="'+kind+'" data-page="'+page+'">'+e(label)+(ico?glyph(ico):'')+'</button>';
const titles={overview:'Главная',tests:'Тесты',proxy:'Telegram Proxy',monitor:'Мониторинг',diagnostics:'Диагностика',editor:'Конструктор',lists:'Списки',journal:'Логи',settings:'Настройки'};
const serviceNames={missing:'Не установлена',stopped:'Остановлена',running:'Работает',pending:'Переключается',denied:'Нет доступа',unknown:'Неизвестно'};
const engineNames={stopped:'Остановлен',running:'Запущен центром',external:'Внешний процесс',unknown:'Неизвестно'};
const proxyNames={missing:'Не установлен',stopped:'Остановлен',external:'Запущен отдельно',running:'Работает',unknown:'Неизвестно'};
let page='overview',state=null,working=false,activeRead=false,composing=false,rev=null,profileChecks=null,importPreview=null,timer=null,seq=0,rendered='',journalFilter='all';
const blocked=()=>working||activeRead||state?.busy;
const call=(command,args={})=>{if(!window.__TAURI__?.core?.invoke)throw Error('Не удалось связаться с Rust. Откройте приложение, а не HTML-файл.');return window.__TAURI__.core.invoke(command,args)};
function toast(text,err=false){q('#notice').textContent=String(text);q('#notice').className=err?'bad':'ok';clearTimeout(timer);timer=setTimeout(()=>q('#notice').textContent='',err?11000:3400);}
const heading=(h,d)=>'<div class="page-heading"><h1>'+e(h)+'</h1><p>'+e(d)+'</p></div>';
const status=(text,kind='neutral')=>'<span class="state-label '+kind+'"><i></i>'+e(text)+'</span>';
const tone=k=>['running','external'].includes(k)?'good':['missing','pending','denied','unknown'].includes(k)?'warn':'neutral';
const panel=(label,content,right='')=>'<section class="pane"><div class="pane-heading"><h2>'+e(label)+'</h2>'+right+'</div>'+content+'</section>';
const line=(head,desc,right='')=>'<div class="setting-row"><div class="grow"><h3>'+e(head)+'</h3>'+(desc?'<p>'+e(desc)+'</p>':'')+'</div><div class="row-control">'+right+'</div></div>';
const toggle=(n,on,label)=>'<button type="button" class="switch" role="switch" aria-label="'+e(label)+'" aria-checked="'+!!on+'" data-pref="'+n+'"'+(blocked()?' disabled':'')+'><span class="track"><span></span></span></button>';
const when=(t,ms=false)=>t?new Date(ms?t:t*1000).toLocaleString('ru-RU'):'—';
const txt=(k,labels)=>labels[k]||'Неизвестно';
function serviceStatus(s){return status(txt(s.kind,serviceNames),tone(s.kind))}
function proxyStatus(p){return status(txt(p.kind,proxyNames),tone(p.kind))}
function controls(){
 const s=state.service,e=state.localEngine,k=state.package;
 const ready=!!k.engine&&!!state.selectedProfile&&k.profiles.includes(state.selectedProfile);
 if(e.kind==='running')return {title:'Zapret запущен',desc:'Локальный профиль · '+(e.profile||'запущен этим центром'),act:'profileStop',label:'Остановить',ico:'stop',live:true};
 if(s.kind==='running')return {title:'Zapret запущен',desc:'Работает установленная служба Windows.',act:'serviceStop',label:'Остановить службу',ico:'stop',live:true};
 if(e.kind==='external')return {title:'Zapret запущен отдельно',desc:'Центр видит процесс другого приложения и не останавливает его.',act:'',label:'Внешний процесс',ico:'power',live:true};
 if(s.kind==='pending'||s.kind==='unknown'||s.kind==='denied'||e.kind==='unknown')return {title:'Состояние не определено',desc:'Проверьте службу и права доступа в диагностике.',act:'refresh',label:'Обновить состояние',ico:'refresh',live:false,issue:true};
 if(ready)return {title:'Zapret остановлен',desc:'Выберите профиль и запустите движок напрямую.',act:'profileStart',label:'Запустить Zapret',ico:'power',live:false};
 if(s.kind==='stopped')return {title:'Zapret остановлен',desc:'Установленная служба готова к запуску.',act:'serviceStart',label:'Запустить службу',ico:'power',live:false};
 return {title:'Выберите пакет Zapret',desc:'Укажите папку существующей установки и выберите профиль.',act:'choosePackage',label:'Выбрать папку',ico:'folder',live:false,issue:true};
}
function proxyActions(p,large=false){
 const b=blocked();
 if(p.kind==='missing')return btn('proxyInstall','Установить прокси',large?'primary':'quiet','download',b);
 if(p.kind==='stopped')return btn('proxyStart','Включить прокси',large?'primary':'quiet','power',b);
 if(p.kind==='running')return btn('telegram','Подключить Telegram',large?'primary':'quiet','link',b)+btn('proxyStop','Остановить','stop-action','stop',b);
 if(p.kind==='external')return btn('telegram','Подключить Telegram',large?'primary':'quiet','link',b);
 return btn('refresh','Обновить','quiet','refresh',b);
}
function logRows(limit,filter='all'){
 const rows=(state.logs||[]).filter(r=>filter==='all'||(filter==='warn'?['warn','error'].includes(r.level):r.level===filter)).slice(0,limit);
 if(!rows.length)return '<p class="empty">Событий пока нет.</p>';
 return '<ul class="log-list">'+rows.map(r=>'<li><time>'+new Date(r.at*1000).toLocaleTimeString('ru-RU',{hour12:false,hour:'2-digit',minute:'2-digit',second:'2-digit'})+'</time><span class="log-level '+e(['ok','warn','error'].includes(r.level)?r.level:'info')+'">'+glyph(r.level==='ok'?'check':r.level==='warn'||r.level==='error'?'alert':'dot')+'</span><span>'+e(r.text)+'</span></li>').join('')+'</ul>';
}
function overview(){
 const c=controls(),s=state.service,k=state.package,l=state.localEngine;
 const idle=l.kind==='stopped'&&['missing','stopped'].includes(s.kind), has=k.profiles.length>0;
 const stop=l.kind==='running'?btn('profileStop','Остановить','stop-action','stop',blocked()):s.kind==='running'?btn('serviceStop','Остановить','stop-action','stop',blocked()):'';
 return '<div class="classic-toolbar">'+heading('Главная',k.path||'Папка пакета не выбрана')+'<div class="action-group">'+go('diagnostics','Диагностика прав','quiet','')+btn('choosePackage','Папка','quiet','folder',blocked())+'</div></div>'+
 '<section class="classic-home"><div class="home-power-zone"><div class="home-quick-actions">'+go('diagnostics','Проверить','quiet','check')+btn('release','Релиз','quiet','download')+'</div><div class="power-stage"><span class="caption">Управление Zapret</span><button type="button" class="power-button '+(c.live?'online':c.issue?'issue':'')+'" data-act="'+e(c.act)+'" aria-label="'+e(c.label)+'" title="'+e(c.label)+'"'+(blocked()||!c.act?' disabled':'')+'><span class="power-core">'+glyph('power')+'</span></button><strong>'+e(c.label)+'</strong></div></div>'+
 '<div class="home-bottom"><section class="home-config"><div class="compact-head"><h2 class="home-card-title">Подключение</h2><div class="home-live-status">'+status(c.live?'Запущено':c.issue?'Требует внимания':'Отключено',c.live?'good':c.issue?'warn':'neutral')+'</div></div><label for="profile">Конфиг</label>'+(has?'<select id="profile"'+(!idle||blocked()?' disabled':'')+'>'+k.profiles.map(n=>'<option '+(state.selectedProfile===n?'selected':'')+'>'+e(n)+'</option>').join('')+'</select>':'<p class="muted">Пакет не выбран</p>')+
 '<dl class="config-metrics"><div><dt>Лучший</dt><dd>'+e(state.legacyBestProfile||'Нет тестов')+'</dd></div><div><dt>Служба</dt><dd>'+serviceStatus(s)+'</dd></div><div><dt>Движок</dt><dd>'+e(k.engine||'Не найден')+'</dd></div></dl><div class="action-group left">'+stop+(c.live?'':s.kind==='stopped'&&c.act!=='serviceStart'?btn('serviceStart','Запустить службу','quiet','play',blocked()):'')+(c.live&&c.act?legacyAction('Перезапуск в классике','quiet'):go('diagnostics','Настроить','text-button'))+'</div></section>'+
 '<section class="home-center-stack"><h2 class="home-card-title">Состояние Zapret</h2><div class="power-state"><h2>'+e(c.title)+'</h2><p>'+e(c.desc)+'</p></div><div class="home-service-mini"><div>'+glyph('proxy')+'<div class="grow"><strong>Telegram Proxy</strong><span>'+proxyStatus(state.proxy)+'</span></div>'+go('proxy','Открыть','text-button')+'</div><div>'+glyph('diag')+'<div class="grow"><strong>Мониторинг</strong><span>'+e(when(state.monitor?.checkedAt))+'</span></div>'+go('monitor','Открыть','text-button')+'</div></div></section>'+
 '<section class="home-logs"><div class="pane-heading"><h2>Быстрые логи</h2>'+go('journal','Все')+'</div>'+logRows(4)+'</section></div></section>';
}
function legacyAction(label='Открыть классическую версию',kind='quiet'){
 return state.classic?btn('classic',label,kind,'link',blocked()):btn('chooseClassic','Указать классический EXE',kind,'folder',blocked());
}
function proxyPower(p){
 const live=p.kind==='running'||p.kind==='external';
 const config=p.kind==='missing'?{act:'proxyInstall',label:'Установить прокси',ico:'download'}:p.kind==='stopped'?{act:'proxyStart',label:'Включить прокси',ico:'power'}:p.kind==='running'?{act:'proxyStop',label:'Остановить прокси',ico:'power'}:p.kind==='external'?{act:'',label:'Внешний процесс',ico:'power'}:{act:'refresh',label:'Обновить состояние',ico:'refresh'};
 return '<div class="tgws-power-stage"><span class="caption">TG WS PROXY · FLOWSEAL</span><button type="button" class="power-button tgws-power-button '+(live?'online':p.kind==='unknown'?'issue':'')+'" data-act="'+e(config.act)+'" aria-label="'+e(config.label)+'" title="'+e(config.label)+'"'+(blocked()||!config.act?' disabled':'')+'><span class="power-core">'+glyph(config.ico)+'</span></button><strong>'+e(config.label)+'</strong><div class="tgws-power-status">'+proxyStatus(p)+'<p>'+e(p.detail)+'</p></div>'+(live?'<div class="action-group center">'+btn('telegram','Подключить Telegram','primary','link',blocked())+'</div>':'')+'</div>';
}
function proxyPage(){
 const p=state.proxy;
 return '<div class="classic-toolbar">'+heading('Telegram Proxy','Локальный TG WS Proxy для Telegram Desktop')+btn('proxyRelease','Официальный проект','quiet','link')+'</div>'+
 '<div class="tgws-layout"><section class="tgws-hero">'+proxyPower(p)+'<div class="tgws-launch">'+line('Запускать вместе с центром','При открытии центра запускается уже установленный прокси.',toggle('autoProxy',state.autoProxy,'Запускать Telegram-прокси вместе с центром'))+'</div><div class="tgws-meta"><div><span>Источник</span><b>Flowseal / GitHub</b></div><div><span>Версия</span><b>'+e(p.version||'—')+'</b></div><div><span>Платформа</span><b>Windows x64</b></div></div>'+
 '<div class="tgws-update">'+line('Обновление компонента','Официальный релиз, проверка SHA‑256.',p.installed?btn('proxyInstall','Обновить','quiet','refresh',blocked()||p.kind!=='stopped'):btn('proxyRelease','Релизы','quiet','link'))+'</div></section>'+
 '<div class="tgws-info">'+panel('Telegram за три шага','<ol class="tgws-steps"><li><span>1</span><div><h3>Скачай и запусти</h3><p>Компонент появляется в системном трее.</p></div></li><li><span>2</span><div><h3>Открой Telegram</h3><p>Нажми «Подключить Telegram» после запуска.</p></div></li><li><span>3</span><div><h3>Подтверди подключение</h3><p>Telegram предложит локальный адрес прокси.</p></div></li></ol>')+panel('Отдельно от Zapret','<p class="tgws-note-copy">Не меняет VPN и системный прокси. В трее работает; при выходе свой процесс остановится.</p>')+'</div></div>';
}
function tests(){
 const k=state.package,checked=profileChecks||[],history=state.legacyHistory||[];
 return '<div class="classic-toolbar">'+heading('Тесты','Проверка конфигураций и архив результатов')+btn('checkProfiles','Проверить файлы','primary','check',blocked()||!k.path)+'</div>'+
 panel('Подбор лучшего general-конфига',line('Проверка совместимости','Нативный загрузчик проверяет формат файла без запуска и сетевых запросов.',status(profileChecks?'Проверка завершена':'Не запускалась',profileChecks?'good':'neutral'))+line('Сетевые тесты','Полный подбор стратегии пока выполняется в классическом центре.',legacyAction('Открыть сетевые тесты'))) +
 panel('Результаты проверки файлов',profileChecks?checked.map(x=>line(x.name,x.detail,status(x.ok?'Читается':'Не поддержан',x.ok?'good':'warn'))).join(''):'<p class="empty">Нажмите «Проверить файлы».</p>')+
 panel('Архив результатов сетевых тестов',history.length?history.map(h=>line(h.config,when(h.checkedAt,true),'<strong>Успешных: '+e(h.ok)+'</strong>')).join(''):'<p class="empty">Импортируйте историю в настройках.</p>',go('settings','Импорт'));
}
function diagnostics(){
 const k=state.package,s=state.service,l=state.localEngine;
 return '<div class="classic-toolbar">'+heading('Диагностика','Проверка локальных файлов, движка и службы Windows')+btn('refresh','Проверить систему','primary','refresh',blocked())+'</div>'+
 '<p class="context-note">Проверяются только локальные компоненты. DNS, сетевые маршруты и служба не изменяются проверкой.</p>'+
 panel('Папка и файлы',line('Папка установки',k.path||'Выберите существующий пакет.',btn('choosePackage',k.path?'Изменить':'Выбрать папку','quiet','folder',blocked()))+k.checks.map(c=>line(c.name,c.note,status(c.ok?'Готово':'Не найдено',c.ok?'good':'warn'))).join(''))+
 panel('Служба Windows',line('Состояние службы',s.detail,serviceStatus(s))+(s.kind==='stopped'?line('Запуск службы','Используется установленная конфигурация.',btn('serviceStart','Запустить','quiet','play',blocked()||l.kind!=='stopped')):s.kind==='running'?line('Работающая служба','Остановка требует подтверждения.',btn('serviceStop','Остановить','stop-action','stop',blocked())):'')+line('Установка и настройка службы','Пока в классическом центре.',legacyAction('Открыть')))+
 panel('Локальный профиль',line('Локальный движок',l.profile||txt(l.kind,engineNames),status(txt(l.kind,engineNames),tone(l.kind)))+line('Совместимость файлов','Проверить поддерживаемые профили в разделе «Тесты».',go('tests','Тесты','quiet'))+line('Права доступа','Если в системе недостаточно прав, центр покажет ошибку, а не будет повышать права молча.',''));
}
function editorPage(){
 return '<div class="classic-toolbar">'+heading('Конструктор','Создание собственной стратегии из существующего профиля')+'</div>'+
 panel('Редактор стратегий',line('Выбранный конфиг',state.selectedProfile||'Профиль не выбран',go('overview','Выбрать на главной'))+line('В Rust пока не перенесён','Полноценный конструктор и запись новых BAT доступны в установленном классическом центре. Эта версия не имитирует сохранение стратегии.',legacyAction('Открыть конструктор')))+
 panel('Проверка совместимости','<p class="empty">Готовую стратегию можно проверить через нативную проверку файлов.</p>',go('tests','Тесты'));
}
function listsPage(){
 const k=state.package;
 return '<div class="classic-toolbar">'+heading('Списки','list-general-user.txt')+btn('readList','Обновить','quiet','refresh',blocked()||!k.path)+'</div>'+
 panel('Пользовательские домены',line('Файл списка','Изменения записываются с резервной копией и проверкой конфликтов.',btn('readList','Редактировать','quiet','log',blocked()||!k.path))+
 '<div class="entry" hidden><label for="domains">Один домен на строку. Комментарии начинаются с #.</label><textarea id="domains" spellcheck="false"></textarea><div class="action-group">'+btn('saveList','Сохранить','primary')+btn('cancelList','Отмена','quiet')+'</div></div>')+
 (!k.path?panel('Пакет не выбран','<p class="empty">Выберите установленный пакет Zapret.</p>',go('diagnostics','Выбрать папку')):'');
}
function monitorPage(){
 const m=state.monitor,rows=state.transitions||[],history=state.legacyHistory||[];
 return '<div class="classic-toolbar">'+heading('Мониторинг','Наблюдение за локальными процессами. Это не проверка доступности сайтов.')+btn('refresh','Проверить сейчас','primary','refresh',blocked())+'</div>'+panel('Фоновый мониторинг',line('Локальный опрос','Работает в том числе в трее. Сетевой монитор и умное автопереключение пока в классическом центре.',legacyAction('Открыть')))+
 '<section class="monitor-strip"><div><span>Служба Windows</span>'+serviceStatus(state.service)+'</div><div><span>Локальный движок</span>'+status(txt(state.localEngine.kind,engineNames),tone(state.localEngine.kind))+'</div><div><span>Telegram</span>'+proxyStatus(state.proxy)+'</div><div><span>Последняя проверка</span><strong>'+e(when(m?.checkedAt))+'</strong></div></section>'+
 panel('Изменения с момента запуска',rows.length?'<div class="data-table"><table><thead><tr><th>Время</th><th>Служба</th><th>Движок</th><th>Telegram</th></tr></thead><tbody>'+rows.map(r=>'<tr><td>'+e(when(r.checkedAt))+'</td><td>'+status(txt(r.service,serviceNames),tone(r.service))+'</td><td>'+status(txt(r.engine,engineNames),tone(r.engine))+'</td><td>'+status(txt(r.proxy,proxyNames),tone(r.proxy))+'</td></tr>').join('')+'</tbody></table></div>':'<p class="empty">Событий пока нет.</p>')+
 panel('История классических тестов',history.length?'<p class="panel-note">Архив результатов, не подтверждение текущей доступности сети. Лучший в старых тестах: <strong>'+e(state.legacyBestProfile||'Не выбран')+'</strong></p><div class="data-table"><table><thead><tr><th>Профиль</th><th>Проверено</th><th>Успешных</th></tr></thead><tbody>'+history.map(h=>'<tr><td>'+e(h.config)+'</td><td>'+e(when(h.checkedAt,true))+'</td><td>'+e(h.ok)+'</td></tr>').join('')+'</tbody></table></div>':'<p class="empty">История пока не импортирована. Сетевые тесты ещё не перенесены в Rust.</p>',go('settings','Импорт'));
}
function journal(){return heading('Логи','Последние 160 событий центра. Секреты Telegram и ссылки подключения не записываются.')+panel('События',logRows(160,journalFilter),'<label class="inline-label" for="journal-filter">Показать</label><select id="journal-filter"><option value="all"'+(journalFilter==='all'?' selected':'')+'>Все</option><option value="warn"'+(journalFilter==='warn'?' selected':'')+'>Ошибки и предупреждения</option><option value="ok"'+(journalFilter==='ok'?' selected':'')+'>Успешные</option></select>');}
const backgroundModes={ambient:'Мягкое свечение',oceanic:'Oceanic · волны',stripe:'Stripe · цветные ленты',off:'Выключен'};
function backgroundValues(s=state){return {effect:Object.hasOwn(backgroundModes,s?.backgroundEffect)?s.backgroundEffect:'ambient',motion:s?.backgroundMotion!==false,strength:Number.isFinite(s?.backgroundStrength)?s.backgroundStrength:70};}
function syncBackground(force=false){
 if(!state||(!force&&document.activeElement?.id==='background-strength'&&!working))return;
 const bg=backgroundValues();window.zccBackground?.setPreferences(bg.effect,bg.motion,bg.strength);
}
function backgroundPreferences(){
 const bg=backgroundValues();const disable=blocked()?' disabled':'';
 const stats=window.zccBackground?.getStats();const fallback=['oceanic','stripe'].includes(bg.effect)&&stats&&!stats.usingWebGL?'WebGL недоступен: упрощённый локальный фон.':'Анимация и цвета работают локально.';
 return line('Фон',fallback, '<select id="background-effect" aria-label="Эффект фона"'+disable+'>'+Object.entries(backgroundModes).map(([v,label])=>'<option value="'+v+'"'+(v===bg.effect?' selected':'')+'>'+e(label)+'</option>').join('')+'</select>')+
 line('Яркость эффекта','Не влияет на яркость текста и кнопок.','<div class="range-control"><input type="range" min="0" max="100" step="5" id="background-strength" aria-label="Яркость эффекта" value="'+bg.strength+'"'+(blocked()||bg.effect==='off'?' disabled':'')+'><output for="background-strength" id="background-value">'+bg.strength+'%</output></div>')+
 line('Анимация фона','Учитывает настройку Windows «Уменьшить движение».',toggle('backgroundMotion',bg.motion,'Анимация фона'));
}
function settings(){
 const s=state.service;
 return heading('Настройки','Параметры Rust-версии хранятся отдельно от классического центра.')+
 '<div class="settings-grid">'+
 panel('Автоматизация',line('Telegram-прокси при запуске','Не добавляет центр в автозагрузку Windows.',toggle('autoProxy',state.autoProxy,'Запускать Telegram-прокси при открытии центра'))+line('Автозапуск Zapret и Windows','Эти параметры ещё доступны только в классической версии.',legacyAction('Открыть')))+
 panel('Внешний вид',backgroundPreferences()+line('Тема','Дополнительные темы классического центра.',legacyAction('Темы')))+
 panel('Игровой фильтр',line('Настройка TCP / UDP','Настраивается в классической версии; Rust использует установленный профиль.',legacyAction('Открыть')))+
 panel('Приложение',line('Версия','Rust · Windows WebView2 · 0.4.0-alpha.3 preview')+line('Обновления','Встроенный Rust-апдейтер пока не перенесён.',btn('release','Релизы GitHub','quiet','link')))+
 panel('Ресурсы и память',line('Свернуть в трей','Не завершает запущенные центром компоненты.',btn('tray','В трей','quiet','',blocked())))+
 panel('Поведение',line('Запускать свёрнутым в трей','При открытии окно скрыто, значок доступен в области уведомлений.',toggle('startMinimized',state.startMinimized,'Запускать центр в трее'))+line('Сворачивать в трей при закрытии','Чтобы полностью завершить центр, выберите «Выйти».',toggle('closeToTray',state.closeToTray,'Сворачивать в трей при закрытии'))+line('Завершить центр','Запущенные этим центром процессы будут остановлены, внешние останутся.',btn('quit','Выйти','quiet','stop',blocked())))+
 panel('Служба Windows',line('Состояние службы',s.detail,serviceStatus(s))+line('Установка / удаление','Доступны в классической версии.',legacyAction('Настроить')))+
 panel('Импорт настроек',line('Классический профиль','Перенос выбранной стратегии, состояния запуска окна и истории тестов. Сетевой автозапуск не переносится.',btn('previewImport','Посмотреть','quiet','log',blocked()))+(importPreview?'<div class="import-preview"><p class="code">'+e(importPreview.fileName)+'</p>'+line('Выбранный профиль',importPreview.selectedProfile||'Не указан')+line('История тестов',String(importPreview.history.length))+line('Запускать в трее',importPreview.startMinimized?'Да':'Нет')+'<div class="action-group">'+btn('applyImport','Импортировать','primary')+btn('cancelImport','Отмена','quiet')+'</div></div>':''))+
 panel('Совместимость',line('Классический центр',state.classic?'Обнаружена установленная версия.':'Укажите установленную версию для расширенных функций.',btn('chooseClassic',state.classic?'Изменить':'Указать EXE','quiet','folder',blocked())))+
 '</div>';
}
const pages={overview,tests,proxy:proxyPage,monitor:monitorPage,diagnostics,editor:editorPage,lists:listsPage,journal,settings};
function render(force=false){
 if(!state)return;
 syncBackground(force);
 document.querySelectorAll('nav [data-page]').forEach(n=>{if(n.dataset.page===page)n.setAttribute('aria-current','page');else n.removeAttribute('aria-current');n.disabled=working||activeRead;});
 const warn=[state.warning,state.isolated?'Тестовый режим: реальные процессы и сеть не изменяются.':''].filter(Boolean).join(' ');
 if(q('#live').textContent!==warn)q('#live').textContent=warn;
 q('#tray').disabled=blocked(); q('#miniStatus').textContent=controls().live?'Запущено':controls().issue?'Требует внимания':'Отключено'; q('#view').setAttribute('aria-busy',String(working||activeRead));
 q('#activity').textContent=working||activeRead?'Выполняется операция…':'';
 if(composing&&page==='lists')return;
 const prev=document.activeElement,key=prev?.dataset?.act??prev?.dataset?.pref,selectId=prev?.tagName==='SELECT'||prev?.id==='background-strength'?prev.id:null;
 if(['profile','background-effect','background-strength'].includes(prev?.id)&&!force&&!working)return;
 const html=pages[page]();
 if(!force&&rendered===html)return;
 rendered=html;q('#view').innerHTML=html;
 // Preserve keyboard focus without moving the scroll when a live state updates.
 if(selectId){q('#'+selectId)?.focus({preventScroll:true});}
 else if(key){const n=[...q('#view').querySelectorAll('[data-act],[data-pref]')].find(x=>(x.dataset.act??x.dataset.pref)===key);if(n&&!n.disabled)n.focus({preventScroll:true});}
}
async function refresh(force=false){const id=++seq;try{const next=await call('snapshot');if(id!==seq)return;state=next;render(force);}catch(err){if(!state)q('#live').textContent=String(err);else toast(err,true);}}
function confirmBox(title,body,ok){const d=q('#modal');if(d.open)return Promise.resolve(false);q('#modal-title').textContent=title;q('#modal-body').textContent=body;q('#modal-ok').textContent=ok;return new Promise(resolve=>{d.addEventListener('close',()=>resolve(d.returnValue==='ok'),{once:true});d.returnValue='cancel';d.showModal();});}
function begin(){working=true;render(true);}
async function end(){working=false;await refresh(true);}
async function action(n){
 if(!state||blocked())return;
 if(n==='cancelImport'){importPreview=null;render(true);return;}
 if(n==='cancelList'){composing=false;rev=null;render(true);return;}
 if(n==='readList'){if(composing&&!await confirmBox('Обновить список?','Несохранённые изменения будут отброшены.','Обновить'))return;composing=false;activeRead=true;render(true);try{const d=await call('read_domains');composing=true;rev=d.revision;const area=q('.entry');if(area){area.hidden=false;q('#domains').value=d.text;q('#domains').focus();}}catch(x){toast(x,true)}finally{activeRead=false;render();}return;}
 if(n==='previewImport'||n==='checkProfiles'){begin();try{if(n==='previewImport'){importPreview=await call('preview_import');if(!importPreview)toast('Классические настройки не найдены',true);}else{profileChecks=await call('check_profiles');toast('Проверка файлов завершена');}}catch(x){toast(x,true)}finally{await end();}return;}
 if(n==='applyImport'){if(!importPreview||!await confirmBox('Импортировать настройки?','Текущие параметры Rust сохранятся в резервной копии. Старый центр и автоматизация не изменятся.','Импортировать'))return;begin();try{await call('apply_import',{revision:importPreview.revision});importPreview=null;toast('Импорт завершён');}catch(x){toast(x,true)}finally{await end();}return;}
 const asks={quit:['Завершить центр?','Центр остановит только собственные процессы и выйдет. Системная служба и внешние процессы останутся как есть.','Выйти'],proxyInstall:['Установить компонент?','Скачать официальный исполняемый файл Flowseal и проверить SHA-256. Установка сама по себе не запускает прокси.','Продолжить'],serviceStop:['Остановить службу?','Это прервёт работу службы zapret до следующего запуска.','Остановить'],saveList:['Сохранить список?','Старые строки будут сохранены в резервной копии.','Сохранить']};
 if(asks[n]&&!await confirmBox(...asks[n]))return;
 if(blocked())return;
 begin();
 try{
  if(n==='quit'){await call('quit_center');return;}
  if(n==='tray'){await call('hide_center');return;}
  const msg=n==='saveList'?await call('save_domains',{text:q('#domains').value,revision:rev}):await call('action',{name:n});
  if(n==='saveList'){composing=false;rev=null;}
  if(n==='choosePackage'||n==='refresh')profileChecks=null;
  toast(msg);
 }catch(x){toast(String(x),true);}finally{await end();}
}
document.addEventListener('input',ev=>{
 if(ev.target.id==='background-strength'&&!blocked()){const bg=backgroundValues();const amount=Number(ev.target.value);q('#background-value').textContent=amount+'%';window.zccBackground?.setPreferences(bg.effect,bg.motion,amount);}
});
document.addEventListener('change',async ev=>{
 if(['background-effect','background-strength'].includes(ev.target.id)&&!blocked()){
  const bg=backgroundValues();const effect=ev.target.id==='background-effect'?ev.target.value:bg.effect;
  const strength=ev.target.id==='background-strength'?Number(ev.target.value):bg.strength;
  begin();try{await call('background_preference',{effect,strength});toast('Фон сохранён');}catch(x){toast(x,true)}finally{await end();}return;
 }
 if(ev.target.id==='journal-filter'){journalFilter=ev.target.value;render(true);return;}
 if(ev.target.id==='profile'&&!blocked()){const name=ev.target.value;begin();try{await call('choose_profile',{name});toast('Выбран профиль для следующего запуска');}catch(x){toast(x,true)}finally{await end();}}
});
document.addEventListener('focusout',ev=>{if(['profile','background-effect','background-strength'].includes(ev.target.id)&&!working)setTimeout(()=>render(),0);});
document.addEventListener('click',async ev=>{
 const b=ev.target.closest('button');if(!b||b.disabled)return;
 if(b.dataset.page){const want=b.dataset.page;if(!titles[want]||want===page||working||activeRead)return;if(composing&&!await confirmBox('Закрыть редактор?','Несохранённые изменения не попадут в файл.','Закрыть'))return;composing=false;rev=null;page=want;q('main').scrollTop=0;render(true);return;}
 if(b.dataset.pref){if(blocked())return;const name=b.dataset.pref,val=b.getAttribute('aria-checked')!=='true';begin();try{await call('preference',{name,value:val});toast('Настройка сохранена');}catch(x){toast(x,true)}finally{await end();}return;}
 if(b.dataset.act)await action(b.dataset.act);
});
window.__TAURI__?.event?.listen('center-visibility',({payload})=>window.zccBackground?.setWindowVisible(payload===true)).catch(()=>{});
refresh(true);setInterval(()=>{if(!document.hidden&&!working&&!activeRead&&!composing&&!q('#modal').open)refresh()},8000);document.addEventListener('visibilitychange',()=>{if(!document.hidden&&!working&&!activeRead&&!composing)refresh()});
