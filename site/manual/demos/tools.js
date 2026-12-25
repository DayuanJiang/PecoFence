// 7.1 从插件商店添加小工具 (lesson id tools): 设置 → 小工具 (ui/settings.html #page-tools): the
// 小工具 switch (on; the page's lede, and the switch and the group 自己写的 under the plugins, are
// left out to make room), then 插件,
// the store's plugins sorted by name as cards, three in a row: the picture (the store's
// picture, the whole of it fitted into a 16:10 area; assets/plugins has the pictures of 便签,
// 待办, 时钟 and 天气 as JPEG files, the Chinese ones (.zh.jpg, the store's screenshot.zh.png) for the
// lessons in 简体中文 and 繁體中文 and the English ones (the store's screenshot.png) for the
// others; a plugin without one shows the plugin glyph), the name, the author and
// version, two lines of the description, grey tags for what reaches past the fence (联网), and a
// button across the card (安装, 正在下载… while it downloads, 已在桌面上 once its fence is there).
// The page first scrolls down to the list. A click on a card opens its details across the list
// under the row of the card (the card gets an accent edge): the picture, name, author and
// version, the whole description, the same button, 「它会做的事」 with the plugin's lines and
// 「在 GitHub 上看介绍」. 安装 opens the
// install warning (plConfirm): 「安装“待办”？」, 「作者 {0}，审查过的版本是 {1}。」, a box with
// 「它会做：」 and the plugin's lines (grey when it only shows content, yellow when it reaches past
// its fence: 天气 联网：wttr.in), then 取消 / 安装并添加. The 待办 plugin (plugins/todo) draws a
// line to type into on top (「添加一件事…」); Enter adds the task as a row with a check box; a
// click ticks it, and done tasks turn grey and go under the others. The 天气 plugin first says
// 「正在从 wttr.in 获取天气…」, then the weather of the network's place.
// The window is the shared settings mock (window.SM, demos/settings-mock.js).
(() => {
    'use strict';
    const { E, ramp, lerp, pathAt, el, put, size, show, text, fence, pointer, drawPointer,
        taskbar, loopFade, T } = PM;

    const D = 13.4;
    const WIN = { x: 18, y: 16, w: 488, h: 392 };
    // The app makes plugin fences 280 x 240 DIP; scaled here to share the right side of the stage.
    const TODO = { x: 532, y: 16, w: 246, h: 168, title: '待办', tool: true };
    const WEATHER = { x: 532, y: 196, w: 246, h: 190, title: '天气', tool: true };
    const AUTHOR = 'DayuanJiang', VERSION = '1.0.0';
    // The store's cards in the page's order (by name); `pic`: the plugin has a picture in the
    // store; `does` (or `net`, a host it connects to) is the list of the install warning and
    // of the details.
    const PLUGINS = [
        { id: 'notes', name: '便签', s: '桌面上的便签。以 [ ] 开头的行是待办，可以直接勾选。', pic: true },
        { id: 'todo', name: '待办', s: '栅栏里的待办清单：输入一件事，做完打勾。内容只存在这台电脑上。', does: ['只显示内容，不联网，也不读剪贴板'], pic: true },
        { id: 'clock', name: '时钟', s: '按 Windows 的格式显示时间和日期，字号随栅栏大小变化。', pic: true },
        { id: 'weather', name: '天气', s: '现在、今天和明天的天气，数据来自 wttr.in，每 30 分钟更新一次。', tags: ['联网'], net: 'wttr.in', reaches: true, pic: true },
    ];
    const PER_ROW = 3, GAP = 4;
    const TASKS = ['交周报', '订会议室'];
    const WEATHER_ROWS = ['Tokyo  18°C  多云', '体感 17°C，湿度 62%，风 9 km/h', '今天 12 到 19°C，明天 13 到 21°C，降雨概率 40%'];

    // The page scrolls to the list (SCROLL1), a click opens 待办's details (OPEN), then as before;
    // the page scrolls on to 天气's card (SCROLL2) and at the end back to the first row (SCROLL3).
    const SCROLL1 = .25, OPEN = 1.3, INSTALL1 = 3.0, OK1 = 4.1, TODO_IN = 4.6, FOCUS = 5.3, TYPE1 = 5.45, ENTER1 = 6.15,
        TYPE2 = 6.3, ENTER2 = 7.05, TICK = 7.8, SCROLL2 = 8.35, INSTALL2 = 9.3, OK2 = 10.3, WEATHER_IN = 10.8, OUTPUT = 11.4,
        SCROLL3 = 11.8;
    const FADE = .12, DOWNLOAD = .5, GROW = .333;
    let PATH, CLICKS, NOTES;
    const at = t => pathAt(t, PATH);
    const lang = () => document.documentElement.lang || 'zh-CN';

    function toolsPage(w) {
        const g = SM.page(w, 'tools');
        SM.header(g, '小工具');
        const top = SM.card(g, { ic: '\uEA86', t: '小工具', s: '关闭后，桌面上的小工具都不显示，脚本也全部停下', textW: g.cardW - 34 - 52 - 24, gap: 6 });
        SM.drawToggle(SM.toggle(top), true);
        SM.h3(g, '插件');
        const pl = SM.block(g, 'tl-lede', 15, 4);
        pl.n.textContent = T('插件只能做它列出的事。商店插件每个版本都经过检查和审查，本地插件没有。点卡片看详情。');
        // a translation may wrap to a second line: the block grows to the text (layout px)
        pl.n.style.height = 'auto';
        pl.h = Math.max(15, pl.n.offsetHeight + 2);
        size(pl.n, g.cardW, pl.h);
        // A picture's area: the store's picture, or the plugin glyph.
        const picture = (parent, p) => {
            const box = el('div', 'tl-pic', parent);
            if (p.pic) {
                const img = el('img', null, box);
                img.src = 'assets/plugins/' + p.id + (lang().startsWith('zh') ? '.zh' : '') + '.jpg';
                img.alt = '';
            } else el('span', 'set-ic', box, '\uEA86');
            return box;
        };
        // What a card and the top of its details show under the name.
        const about = (parent, p, desc) => {
            el('div', 'tl-by', parent, `${AUTHOR} · ${VERSION}`);
            el('div', desc, parent, T(p.s));
            if (p.tags) {
                const tags = el('div', 'tl-tags', parent);
                p.tags.forEach(x => el('span', null, tags, T(x)));
            }
        };
        // A block as tall as what is in it (layout px; `guess` while the stage is not laid out).
        const fit = (b, guess) => {
            b.n.style.height = 'auto';
            b.h = b.n.offsetHeight || guess;
            size(b.n, g.cardW, b.h);
        };
        const cards = {}, rows = [];
        let det = null;
        PLUGINS.forEach((p, i) => {
            if (i % PER_ROW === 0) rows.push(SM.block(g, 'tl-row', 0, GAP));
            const row = rows[rows.length - 1];
            const n = el('div', 'tl-card', row.n);
            // a card is a third of the list wide, also in a row that is not full
            n.style.width = ((g.cardW - (PER_ROW - 1) * GAP) / PER_ROW).toFixed(2) + 'px';
            const pic = picture(n, p);
            el('div', 'tl-name', n, T(p.name));
            about(n, p, 'tl-desc');
            cards[p.id] = { n, pic, p, row, btns: [el('div', 'tl-btn', n, T('安装'))] };
            // the details of 待办, under the row of its card
            if (p.id === 'todo') det = SM.block(g, 'tl-detail', 0, GAP);
        });
        rows.forEach(row => fit(row, 160));
        const body = el('div', 'tl-dbody', det.n), head = el('div', 'tl-dhead', body), todo = cards.todo.p;
        picture(head, todo);
        const side = el('div', null, head);
        el('div', 'tl-dname', side, T(todo.name));
        about(side, todo, 'tl-ddesc');
        cards.todo.btns.push(el('div', 'tl-btn', side, T('安装')));
        el('div', 'tl-dt', body, T('它会做的事'));
        const ul = el('ul', null, body);
        todo.does.forEach(x => el('li', null, ul, T(x)));
        el('div', 'tl-btn', body, T('在 GitHub 上看介绍'));
        fit(det, 150);
        det.full = det.h;
        det.on = false;
        SM.stack(g);
        // How far the page is scrolled at the list: its sentence on top, or the first row on top
        // where a translation's longer details would end below the window otherwise. And at the
        // row of 天气 with the details open over it.
        const first = rows[0], last = cards.weather.row;
        const s1 = first.y + first.h + GAP + det.full + 6 - w.mainH > pl.y - 2 ? first.y - 4 : pl.y - 2;
        const s2 = Math.max(s1, last.y + det.full + GAP + last.h + 8 - w.mainH);
        return { g, cards, det, s1, s2 };
    }

    // The install warning over the window: a dimmed window, the dialog in the middle of its page.
    function dialog(w, p) {
        const back = el('div', 'tl-back', w.n);
        size(back, w.w, w.h);
        put(back, 0, 0);
        const d = el('div', 'tl-dlg', back);
        const dw = Math.min(300, w.mainW - 24);
        el('div', 'tl-dlg-h', d, T('安装“{0}”？').replace('{0}', T(p.name)));
        el('div', 'tl-dlg-p', d, T('作者 {0}，审查过的版本是 {1}。').replace('{0}', AUTHOR).replace('{1}', VERSION));
        const box = el('div', 'tl-dlg-warn' + (p.reaches ? '' : ' plain'), d);
        el('div', 'tl-dlg-p', box, T('它会做：'));
        const ul = el('ul', null, box);
        if (p.net) el('li', null, ul, T('联网：{0}').replace('{0}', p.net));
        (p.does || []).forEach(x => el('li', null, ul, T(x)));
        el('div', 'tl-dlg-p', box, T('插件只能做这里列出的事，每个版本都经过自动检查和审查。'));
        const btns = el('div', 'tl-dlg-btns', d);
        const cancel = el('div', 'tl-dlg-btn', btns, T('取消'));
        const ok = el('div', 'tl-dlg-btn acc', btns, T('安装并添加'));
        d.style.width = dw + 'px';
        const dh = d.offsetHeight;
        const x = w.navW + (w.mainW - dw) / 2, y = Math.max(40, (w.h - dh) / 2);
        put(d, x, y);
        // the stage centre of 安装并添加, measured once the dialog is laid out
        const okAt = { x: WIN.x + x + ok.offsetLeft + ok.offsetWidth / 2, y: WIN.y + y + btns.offsetTop + ok.offsetTop + ok.offsetHeight / 2 };
        return { back, d, ok, cancel, okAt };
    }

    function build(root) {
        const r = {};
        el('div', 'wall', root);
        r.scene = el('div', 'scene', root);
        const S = r.scene;

        const w = r.w = SM.win(S, WIN);
        w.foot.textContent = T('{0} 个栅栏 · {1} 个项目').replace('{0}', '4').replace('{1}', '26');
        const P = r.page = toolsPage(w);
        r.dlg1 = dialog(w, PLUGINS[1]);
        r.dlg2 = dialog(w, PLUGINS[3]);

        // the 待办 fence: the line to type into, then a row per task
        r.T = fence(S, { ...TODO });
        r.add = el('div', 'tl-add', r.T.body);
        r.addText = el('span', null, r.add);
        r.caret = el('span', 'tl-caret', r.add);
        r.lines = el('div', 'tl-lines tl-tasks', r.T.body);
        r.tasks = TASKS.map(s => {
            const n = el('div', 'tl-line todo', r.lines);
            const box = el('div', 'tl-box', n);
            box.innerHTML = '<svg viewBox="0 0 12 12" aria-hidden="true"><path d="m2.6 6.3 2.3 2.3 4.6-4.9" fill="none" ' +
                'stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>';
            el('span', null, n, T(s));
            return n;
        });
        r.empty = el('div', 'tl-line tl-gray', r.lines, T('还没有待办。点上面一行，输入后按 Enter。'));

        // the 天气 fence: fetching first, then the weather and the time it came
        r.W = fence(S, { ...WEATHER });
        r.wait = el('div', 'tl-line tl-gray tl-wait', r.W.body, T('正在从 wttr.in 获取天气…'));
        r.out = el('div', 'tl-out', r.W.body);
        WEATHER_ROWS.forEach((l, i) => el('div', 'tl-line' + (i === 0 ? ' tl-big' : ''), r.out, T(l)));
        const time = /^en/.test(lang()) ? '10:24 AM' : '10:24';
        el('div', 'tl-line tl-gray tl-small', r.out, T('{0} 更新，点一下刷新').replace('{0}', time));

        r.ptr = pointer(S);
        taskbar(root);

        // targets: the stage centre of a card's part as the page lies now (not scrolled, the
        // details closed); `dy` is how far it has moved by the time it is clicked.
        const scale = root.getBoundingClientRect().width / 800 || 1, origin = root.getBoundingClientRect();
        const mid = (n, dy) => {
            const q = n.getBoundingClientRect();
            return { x: (q.left + q.width / 2 - origin.left) / scale, y: (q.top + q.height / 2 - origin.top) / scale + dy };
        };
        const card = mid(P.cards.todo.pic, -P.s1);
        const install1 = mid(P.cards.todo.btns[0], -P.s1);
        const install2 = mid(P.cards.weather.btns[0], P.det.full + GAP - P.s2);
        const ok1 = r.dlg1.okAt, ok2 = r.dlg2.okAt;
        const addAt = { x: TODO.x + 70, y: TODO.y + 32 + 14 };
        const boxAt = { x: TODO.x + 14 + 6.5, y: TODO.y + 32 + 34 + 8.5 };

        PATH = [
            [0, 330, 300], [0.7, 330, 300],                                   // the page scrolls to the list
            [1.15, card.x, card.y], [1.6, card.x, card.y],                    // the 待办 card: its details
            [2.4, card.x, card.y],
            [2.85, install1.x, install1.y], [3.25, install1.x, install1.y],   // 待办 › 安装
            [3.85, ok1.x, ok1.y], [4.3, ok1.x, ok1.y],                        // 安装并添加
            [5.1, addAt.x, addAt.y], [5.5, addAt.x, addAt.y],                 // the line to type into
            [6.6, addAt.x + 60, addAt.y + 70], [7.3, addAt.x + 60, addAt.y + 70],   // aside while typing
            [7.65, boxAt.x, boxAt.y], [8.0, boxAt.x, boxAt.y],               // tick the first task
            [8.4, 330, 300], [8.85, 330, 300],                                // the page scrolls to 天气
            [9.15, install2.x, install2.y], [9.5, install2.x, install2.y],    // 天气 › 安装
            [10.1, ok2.x, ok2.y], [10.5, ok2.x, ok2.y],                       // 安装并添加
            [11.0, 330, 300], [12.25, 330, 300],                              // the page scrolls back
            [12.8, 519, 380], [D, 519, 380],                                  // rest below the fences
        ];
        CLICKS = [{ t: OPEN }, { t: INSTALL1 }, { t: OK1 }, { t: FOCUS }, { t: TICK }, { t: INSTALL2 }, { t: OK2 }];
        NOTES = [[TYPE1 + .2, ENTER2 + .3, '按 Enter 加上', TODO.x + TODO.w, TODO.y + TODO.h + 8, 'abs', 'right']];
        return r;
    }

    // A new plugin fence fades in (167 ms) while growing from 97 % (as portal.js).
    function appear(f, t, at0) {
        if (!show(f.n, t >= at0)) return;
        const o = ramp(t, at0, at0 + .167, E.lin), s = lerp(.97, 1, ramp(t, at0, at0 + .25));
        put(f.n, f.x, f.y, o, ` scale(${s.toFixed(4)})`);
    }

    // Whether stage point q is on element n as it lies now.
    function on(n, q) {
        if (!q) return false;
        const stage = n.closest('.stage-inner'), s = stage.getBoundingClientRect(), b = n.getBoundingClientRect();
        const k = s.width / 800 || 1, x = (b.left - s.left) / k, y = (b.top - s.top) / k;
        return q.x >= x && q.x <= x + b.width / k && q.y >= y && q.y <= y + b.height / k;
    }

    // A card's button (and the same button in its details): 安装, then 正在下载… from the click on
    // 安装并添加, then 已在桌面上, greyed. `ok` null: a plugin the lesson does not install.
    function drawButtons(card, t, install, ok, p) {
        const label = ok == null || t < ok ? '安装' : t < ok + DOWNLOAD ? '正在下载…' : '已在桌面上';
        card.btns.forEach((b, i) => {
            text(b, T(label));
            b.classList.toggle('tl-dis', label !== '安装');
            b.classList.toggle('hot', label === '安装' && on(b, p));
            b.classList.toggle('down', i === 0 && install != null && t >= install - .08 && t < install + .03);
        });
    }

    function drawDialog(dlg, t, open, ok, p) {
        const on = t >= open && t < ok + FADE;
        if (!show(dlg.back, on)) return;
        dlg.back.style.opacity = t < ok ? ramp(t, open, open + FADE, E.lin) : 1 - ramp(t, ok, ok + FADE, E.lin);
        const hot = (n, q) => {
            if (!q) return false;
            const r = n.getBoundingClientRect(), s = dlg.back.getBoundingClientRect();
            const k = s.width / WIN.w || 1;
            const x = WIN.x + (r.left - s.left) / k, y = WIN.y + (r.top - s.top) / k;
            return q.x >= x && q.x <= x + r.width / k && q.y >= y && q.y <= y + r.height / k;
        };
        dlg.ok.classList.toggle('hot', hot(dlg.ok, p));
        dlg.ok.classList.toggle('down', t >= ok - .08 && t < ok + .03);
    }

    function render(t, r, { looped }) {
        r.scene.style.opacity = loopFade(t, D, looped);
        const p = at(t);
        const P = r.page;

        // the page: scrolled to the list, later to the row of 天气; 待办's details grow open under
        // its row (333 ms, as the app's cards) and its card gets the accent edge
        P.g.scroll = lerp(0, P.s1, ramp(t, SCROLL1, SCROLL1 + .4, E.p2p))
            + (P.s2 - P.s1) * (ramp(t, SCROLL2, SCROLL2 + .45, E.p2p) - ramp(t, SCROLL3, SCROLL3 + .45, E.p2p));
        P.det.on = t >= OPEN;
        P.det.h = P.det.full * ramp(t, OPEN, OPEN + GROW);
        size(P.det.n, P.g.cardW, P.det.h);
        P.cards.todo.n.classList.toggle('open', t >= OPEN);
        SM.stack(P.g);
        SM.drawNav(r.w, t, [[0, 'tools']], [], p);
        const dialogOpen = (t >= INSTALL1 && t < OK1) || (t >= INSTALL2 && t < OK2);
        const q = dialogOpen ? null : p;
        drawButtons(P.cards.todo, t, INSTALL1, OK1, q);
        drawButtons(P.cards.weather, t, INSTALL2, OK2, q);
        for (const id of ['notes', 'clock']) drawButtons(P.cards[id], t, null, null, q);
        for (const c of Object.values(P.cards)) c.n.classList.toggle('hot', on(c.n, q));
        drawDialog(r.dlg1, t, INSTALL1 + .03, OK1, p);
        drawDialog(r.dlg2, t, INSTALL2 + .03, OK2, p);

        // the 待办 fence: the typed task in the top line, a row for each Enter; the first task,
        // ticked, turns grey and goes under the other
        appear(r.T, t, TODO_IN);
        const typing1 = t >= TYPE1 && t < ENTER1, typing2 = t >= TYPE2 && t < ENTER2;
        const typed = typing1 ? SM.typed(t, TYPE1, T(TASKS[0]), .12, .6) : typing2 ? SM.typed(t, TYPE2, T(TASKS[1]), .12, .6) : '';
        text(r.addText, typed || T('添加一件事…'));
        r.add.classList.toggle('ph', !typed);
        const focused = t >= FOCUS && t < TICK - .25;
        show(r.caret, focused && Math.floor((t - FOCUS) / .5) % 2 === 0);
        r.add.classList.toggle('focus', focused);
        const added = (t >= ENTER1) + (t >= ENTER2);
        r.tasks.forEach((n, i) => show(n, i < added));
        show(r.empty, added === 0);
        const done = t >= TICK;
        r.tasks[0].classList.toggle('done', done);
        // done tasks go under the open ones
        if (done && r.lines.firstChild === r.tasks[0]) r.lines.appendChild(r.tasks[0]);
        if (!done && r.lines.firstChild !== r.tasks[0]) r.lines.insertBefore(r.tasks[0], r.lines.firstChild);
        PM.drawChip(r.chip || (r.chip = el('div', 'chip', r.scene)), t, NOTES, p);

        // the 天气 fence: fetching, then the weather
        appear(r.W, t, WEATHER_IN);
        const out = t >= OUTPUT;
        show(r.wait, !out);
        show(r.out, out);
        if (out) r.out.style.opacity = ramp(t, OUTPUT, OUTPUT + .12, E.lin);

        drawPointer(r.ptr, t, p, { clicks: CLICKS, chips: [], at });
    }

    PM.register('tools', { duration: D, poster: 12.9, build, render });
})();