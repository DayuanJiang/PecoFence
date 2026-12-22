// 5.2 鼠标移上去才显示标题栏: 设置 → 常规, scrolled down past 外观, 桌面与启动, 隐藏栅栏 and
// 收起与展开 to 标题栏与标签页 (ui/settings.html order), → 「鼠标悬停时才显示标题栏」 hides the title
// rows (the glass starts at the icons), the pointer brings them back fence by fence, and 栅栏 page
// (wheel down to the end of 外观) → 「显示标题栏」 → 「始终显示」 keeps 程序's title row for good. The window is the shared settings mock (window.SM,
// demos/settings-mock.js). fence_window/render.rs title_state: the plate's top edge glides 167 ms
// decelerate, the title fades 83 ms linear; the window and its icons never move
// (roll.rs title_visible_target: pointer anywhere over the window).
(() => {
    'use strict';
    const { E, ramp, lerp, inside, pathAt, spans, spanFade, el, put, size, local, icon, fence, pointer,
        drawPointer, taskbar, loopFade, T, TITLE_H } = PM;

    const D = 12.0;
    const WIN = { x: 18, y: 16, w: 488, h: 392 };
    const F1 = { x: 532, y: 44, w: 246, h: 124 };            // 程序
    const F2 = { x: 532, y: 176, w: 246, h: 204 };           // 文件与文档
    const PLATE_S = .25, TITLE_S = .12;                      // 167 / 83 ms, slowed a little to read

    // 常规 below what SM.generalPage builds (语言, 外观, 图标 › 默认图标大小), in the page's order with
    // its Segoe Fluent glyphs; defaults from model.rs (Settings, IconSettings, RollUpSettings,
    // SnappingSettings). v: the chosen item of a list card (a switch card otherwise); o: card
    // options (child cards are indented)
    const ICON_TINTS = [null, '60CDFF', '10893E', 'F7630C', 'E74856', '8764B8', '7A7574'];   // 不着色 … 灰
    // 桌面与启动: Windows 桌面图标 is 隐藏, so 关闭 PecoFence 时保持… shows under it (bindDesktopIcons)
    const DESKTOP = [
        { ic: '\uE7E8', t: '随 Windows 启动', on: true },
        { ic: '\uE90E', t: '显示托盘图标', s: '关闭后，任务栏角落不再显示 PecoFence 的图标，有通知要提醒你时才暂时出现。要打开设置，再启动一次 PecoFence；要退出，点下面的“退出”', on: true },
        { ic: '\uE8A9', t: 'Windows 桌面图标', s: 'Windows 自己的图标不显示，桌面上的文件都由 PecoFence 显示', v: '隐藏（推荐）', o: { gap: 1 } },
        { t: '退出 PecoFence 时保持 Windows 桌面图标隐藏', s: '打开后，下次登录时桌面图标不会闪现。PecoFence 没有运行时桌面上没有图标；要恢复，右键桌面选“查看”→“显示桌面图标”', on: false, o: { indent: 22 } },
        { ic: '\uE8B3', t: '在桌面空白处拖出矩形时显示“新建栅栏”按钮', s: '松开鼠标后在矩形旁边显示“新建栅栏”和“在此显示文件夹…”，几秒后消失。关闭后拖出矩形只用来框选', on: true },
        { ic: '\uE712', t: '在桌面右键菜单里显示“新建栅栏”', s: '在桌面空白处点右键就能新建栅栏。Windows 11 上它在“显示更多选项”里面', on: true, o: { keep: true } },
        { ic: '\uE7C4', t: '每个虚拟桌面各用一套栅栏', s: '打开后，新建的栅栏只在当前虚拟桌面显示。已有的栅栏不变，可以在栅栏右键菜单或“栅栏”页里改', on: false },
        { ic: '\uE82F', t: '功能提示', s: '用得上某个功能时提示一次，例如栅栏多了可以收起、常开的文件夹可以放到桌面上。每条只出现一次', on: true },
    ];
    // 隐藏栅栏: 临时显示 Windows 桌面 is one card with its shortcut box (none set) and 包含 Win 键.
    // 收起与展开: 悬停等待时间 shows under 收起的栅栏怎么展开 while that is 鼠标停在上面时 (hoverSpeedCard)
    const QUICK_HIDE = { ic: '\uE890', t: '双击桌面空白处隐藏或显示栅栏', on: true };
    const WINDOWS_DESKTOP = { ic: '\uE7F4', t: '临时显示 Windows 桌面', s: '按快捷键隐藏所有栅栏、显示 Windows 桌面图标，再按一次恢复；托盘菜单里也有这一项' };
    const ROLL = [
        { ic: '\uE70D', t: '收起的栅栏怎么展开', s: '停在上面展开的栅栏，鼠标移开后自动收起；单击标题展开的，再单击标题收起；不管选哪种，双击标题或点折叠箭头都能展开和收起', v: '鼠标停在上面时', o: { gap: 1 } },
        { t: '悬停等待时间', s: '鼠标停多久才展开栅栏，悬停切换标签页也等这么久。刚展开或切换过一个后，接着移到的下一个不用等。“默认”跟随 Windows 的鼠标悬停时间', v: '默认', o: { indent: 22 } },
        { ic: '\uEC4A', t: '展开动画快慢', s: '栅栏展开和收起的动画放得快一些还是慢一些，悬停展开和单击展开都一样。Windows 的动画效果关闭时没有动画', v: '默认' },
        { ic: '\uE74B', t: '展开时把下面的栅栏推开', s: '收起后它们会回到原位', on: true },
    ];
    const TITLE_BAR = [
        { ic: '\uE737', t: '鼠标悬停时才显示标题栏', s: '平时只显示图标，让桌面更清爽；每个栅栏可在“栅栏”页单独设置', on: false },
        { ic: '\uE70E', t: '隐藏标题栏右侧的项目数和折叠箭头', s: '标题栏只显示名称；双击标题或用右键菜单收起和展开', on: false },
        { ic: '\uE90C', t: '标签栏位置', s: '有多个标签页时，标签排在标题栏里，或在栅栏左侧排成一列', v: '顶部' },
        { ic: '\uE7C3', t: '鼠标悬停时切换标签页', s: '鼠标在标签页上停留片刻就切换过去，不用点击；切换过一次后，再移到别的标签页上会马上切换', on: true },
    ];
    const TARGET = 0;
    // The pages go on below what is built (常规: 吸附与对齐; 栅栏: 布局, 行为): only the scrollbar
    // thumb needs their height.
    const GEN_MORE = 120, FEN_MORE = 440;
    // 栅栏 page: 色调 palette (fence_options.rs TINT_PALETTE) and the 「显示标题栏」 options
    const SWATCHES = [null, 'E74856', 'F7630C', 'FFB900', '10893E', '00B7C3', '0078D4', '8764B8', 'E3008C', '7A7574'];
    const OPTIONS = ['跟随常规设置', '始终显示', '鼠标悬停时显示'];

    const SCROLL_A = .62, SCROLL_B = 1.45;                   // wheel: top of 常规 → 标题栏与标签页
    const TOG_AT = 1.85, NAV_AT = 7.3, SEL_AT = 8.8, PICK_AT = 9.55;
    const FEN_SCROLL = 44, FEN_SCROLL_A = 8.1, FEN_SCROLL_B = 8.5;   // wheel: 栅栏 page, 显示标题栏 comes into view
    let PATH, CLICKS, CHIPS, POP, SCROLL;
    const at = t => pathAt(t, PATH);

    // A card with a switch on the right (the page's .card > .toggle).
    function toggleCard(pg, { ic, t, s, on }, o = {}) {
        const b = SM.card(pg, { ic, t, s, textW: pg.cardW - 34 - 52 - 24, ...o });
        const c = SM.toggle(b);
        SM.drawToggle(c, on);
        return c;
    }

    // A card with a list on the right (the page's .card > select).
    function selectCard(pg, { ic, t, s, v }, o = {}) {
        const sw = 130;
        return SM.select(SM.card(pg, { ic, t, s, textW: pg.cardW - sw - 60, ...o }), v, sw);
    }
    // A switch card or a list card, by whether d names a chosen item.
    const anyCard = (pg, d) => d.v ? selectCard(pg, d, d.o) : toggleCard(pg, d, d.o);

    function generalPage(w) {
        const { g, tiles } = SM.generalPage(w);
        SM.drawTiles(tiles, false, null, false);
        const sw = 130;
        const tint = SM.card(g, { ic: '\uE790', t: '图标着色', textW: 100, gap: 1 });
        ICON_TINTS.forEach((hex, i) => {
            const c = SM.ctrl(tint, 'set-sw' + (hex ? '' : ' none on'), 15, 15,
                { right: 10 + (ICON_TINTS.length - 1 - i) * 19.5, label: null });
            if (hex) c.n.style.background = '#' + hex;
        });
        // 图标着色强度 is greyed out while no tint is chosen (bindIconTint → enableStrength)
        const strength = SM.card(g, { t: '图标着色强度', h: 32, indent: 22, textW: 120 });
        SM.select(strength, '中', sw);
        strength.n.style.opacity = .55;
        toggleCard(g, { ic: '\uE793', t: '图标融入背景', s: '图标颜色淡一点，桌面更清爽。鼠标移进栅栏时，里面的图标恢复原色', on: false });
        toggleCard(g, { ic: '\uE71B', t: '显示快捷方式箭头', s: '和 Windows 桌面一样，在快捷方式图标的左下角显示小箭头', on: true });

        SM.h3(g, '桌面与启动');
        DESKTOP.forEach(d => anyCard(g, d));

        SM.h3(g, '隐藏栅栏');
        toggleCard(g, QUICK_HIDE);
        // the shortcut box and 包含 Win 键 go under the text, as the page wraps them when narrow
        const wd = SM.card(g, { ...WINDOWS_DESKTOP, h: 51, textW: g.cardW - 34 - 12 });
        wd.t.style.top = '7px';
        wd.n.querySelector('.set-ic').style.top = '8px';
        const winKey = SM.ctrl(wd, 'set-chk', 40, 13, { right: 10, top: 28, label: null });
        el('i', null, winKey.n);
        SM.grow(winKey, Math.ceil(SM.natW(el('span', null, winKey.n, T('包含 Win 键')))) + 16);
        SM.button(wd, '未设置', 120, { right: 22 + winKey.w, top: 24 }).v.style.color = '#8a8a8a';
        selectCard(g, { ic: '\uE7C4', t: '显示桌面 (Win+D) 时', v: '保持栅栏可见' });

        SM.h3(g, '收起与展开');
        ROLL.forEach(d => anyCard(g, d));

        const head = SM.h3(g, '标题栏与标签页');
        const toggles = TITLE_BAR.map(d => anyCard(g, d));

        SM.h3(g, '吸附与对齐');
        toggleCard(g, { ic: '\uE8E3', t: '移动栅栏时吸附对齐', s: '拖动时吸附到其他栅栏、屏幕边缘和屏幕中线；按住 Alt 可暂时不吸附', on: true }, { gap: 1 });
        toggleCard(g, { t: '显示对齐参考线', on: true }, { h: 32, indent: 22 });
        selectCard(g, { ic: '\uECA5', t: '栅栏间距', s: '移动和调整大小时，栅栏之间以及与屏幕边缘保持的距离', v: '8 px' });
        toggleCard(g, { ic: '\uE80A', t: '调整大小时按整行整列对齐', s: '宽度按整列、高度按整行；关闭后可自由调整大小，图标自动铺满', on: false });
        g.contentH = SM.stack(g) + GEN_MORE;
        return { g, head, toggles };
    }

    // 栅栏 page from the top (showPage resets the scroll), 程序 selected. 显示标题栏 is the last card of
    // 外观, just below the view until the page is scrolled.
    function fencesPage(w) {
        const f = SM.page(w, 'fences');
        SM.header(f, '栅栏');
        const picker = SM.block(f, 'set-pick', 30, 0);
        SM.select(picker, '程序', 160, { left: 2, top: 0 });
        const count = el('span', 'set-s', picker.n, T('{0} 个栅栏').replace('{0}', '2'));
        Object.assign(count.style, { right: '16px', top: '5px', color: '#8a8a8a' });
        SM.drawInput(SM.input(SM.card(f, { ic: '', t: '栅栏名称', textW: 160 }), '', 140), '程序', false, 0);
        toggleCard(f, { ic: '', t: '自动高度', s: '高度跟随内容行数，内容增减时平滑过渡', on: false });
        SM.h3(f, '外观');
        SM.select(SM.card(f, { ic: '', t: '不透明度', s: '全透明：平时不显示玻璃，鼠标悬停时显示；收起后只留标题，鼠标移上去才显示玻璃。更透明：底色更淡。更厚实：多一层底色', textW: 190 }), '默认', 100);
        const tint = SM.card(f, { ic: '', t: '色调', s: '给玻璃染上一层颜色，标签页的色条随之变化', textW: 88 });
        SWATCHES.forEach((hex, i) => {
            const c = SM.ctrl(tint, 'set-sw' + (hex ? '' : ' none on'), 15, 15, { right: 10 + (SWATCHES.length - 1 - i) * 19.5, label: null });
            if (hex) c.n.style.background = '#' + hex;
        });
        // 只给标题栏上色 shows only with a tint, 标签页颜色 only with tabs. The line of 标题颜色 is the
        // reason why 跟随色调 is greyed for a fence without a 色调: it shows in the row (keep).
        SM.select(SM.card(f, { ic: '', t: '标题颜色', s: '要跟随色调，请先选一种色调', keep: true, textW: 190 }), '跟随主题', 100);
        SM.select(SM.card(f, { ic: '', t: '标题字号', s: '栅栏标题和标签页文字的大小', textW: 190 }), '标准', 100);
        const mode = SM.select(SM.card(f, { ic: '', t: '显示标题栏', s: '鼠标悬停时显示：平时隐藏标题栏，鼠标移到栅栏上才出现',
            textW: f.cardW - 34 - 120 - 24 }), OPTIONS[0], 120);
        f.contentH = SM.stack(f) + FEN_MORE;
        return { f, mode };
    }

    // [[t, 0 | 1], ...] where a boolean target flips, sampled like PM.spans.
    function flips(test) {
        const ev = [];
        let cur = test(0);
        for (let t = 0; t <= D; t += 1 / 120) {
            const v = test(t);
            if (v !== cur) ev.push([t, v ? 1 : 0]);
            cur = v;
        }
        return { init: test(0) ? 1 : 0, ev };
    }

    // A tween retargeted at every flip (motion.rs Tween::retarget), as a pure function of t.
    function tween(t, { init, ev }, dur, e) {
        let v = init;
        for (const [te, to] of ev) {
            if (t < te) break;
            v = lerp(v, to, ramp(t, te, te + dur, e));
        }
        return v;
    }

    function build(root) {
        const r = {};
        el('div', 'wall', root);
        r.scene = el('div', 'scene', root);
        const S = r.scene;

        const w = r.w = SM.win(S, WIN);
        w.foot.textContent = T('{0} 个栅栏 · {1} 个项目').replace('{0}', '2').replace('{1}', '9');
        ({ g: r.gen, head: r.head, toggles: r.toggles } = generalPage(w));
        ({ f: r.fen, mode: r.mode } = fencesPage(w));
        r.thumb = el('div', 'xs-thumb', w.main);       // main::-webkit-scrollbar-thumb (always shown)

        r.A = fence(S, { ...F1, title: '程序' });
        r.B = fence(S, { ...F2, title: '文件与文档' });
        [['url', '项目主页'], ['exe', '截图工具'], ['url', '在线文档']].forEach(([k, l], i) => {
            const s = local(i, 3);
            put(icon(r.A.body, k, l), s.x, s.y);
        });
        [['pdf', '合同.pdf'], ['docx', '周报.docx'], ['xlsx', '预算.xlsx'], ['txt', '待办.txt'], ['pdf', '发票.pdf'], ['folder', '素材']]
            .forEach(([k, l], i) => {
                const s = local(i, 3);
                put(icon(r.B.body, k, l), s.x, s.y);
            });
        r.pop = SM.popup(S, OPTIONS, r.mode.w);
        r.ptr = pointer(S);
        taskbar(root);

        // targets: the switch once 标题栏与标签页 is at the top, the 栅栏 nav item, the select and its list.
        // SM.box / SM.at miss a card's CSS left (.set-card left 12px on top of stack's CARD_X), so
        // the real offset is measured once here (0 if the mock gets fixed).
        const scale = root.getBoundingClientRect().width / 800 || 1;
        const dx = (r.mode.n.getBoundingClientRect().left - root.getBoundingClientRect().left) / scale - SM.box(r.mode).x;
        const fix = q => ({ ...q, x: q.x + dx });
        SCROLL = r.head.y - 2;
        r.gen.scroll = SCROLL;
        const tog = fix(SM.switchAt(r.toggles[TARGET]));
        r.gen.scroll = 0;
        const nav = SM.navAt(w, 'fences');
        r.fen.scroll = FEN_SCROLL;
        const sel = fix(SM.at(r.mode, -20, 0));
        const sb = fix(SM.box(r.mode));
        r.fen.scroll = 0;
        const below = sb.y + sb.h + 2;
        POP = { x: sb.x, y: below + r.pop.h <= 422 ? below : sb.y - 2 - r.pop.h };   // no room below: opens upwards
        const pick = { x: POP.x + 44, y: POP.y + SM.popRow(r.pop, '始终显示') };

        PATH = [
            [0, 400, 384], [0.3, 400, 384],
            [0.6, 330, 340], [1.5, 330, 340],                       // over the 常规 page: wheel down
            [1.75, tog.x, tog.y], [2.2, tog.x, tog.y],              // the 标题栏与标签页 switch
            [3.05, 600, 104], [3.35, 600, 104],                     // into 程序
            [3.85, 712, 62], [4.25, 712, 62],                       // over its title row
            [5.05, 650, 292], [5.45, 650, 292],                     // down into 文件与文档
            [6.15, 655, 402], [6.6, 655, 402],                      // out onto the desktop
            [7.2, nav.x, nav.y], [7.6, nav.x, nav.y],
            [8.1, sel.x, sel.y], [9.05, sel.x, sel.y],              // over the 栅栏 page: wheel down, then the list
            [9.45, pick.x, pick.y], [9.9, pick.x, pick.y],
            [10.6, 655, 402], [D, 655, 402],
        ];
        CLICKS = [{ t: TOG_AT }, { t: NAV_AT }, { t: SEL_AT }, { t: PICK_AT }];
        CHIPS = [[.65, 1.4, '向下滚动', -96, 14], [1.6, 2.1, '点开关', -60, 16], [2.4, 3.25, '移上去', 566, 14, 'abs'],
            [5.85, 6.45, '移开', 16, -14], [FEN_SCROLL_A, FEN_SCROLL_B + .1, '向下滚动', -96, 14]];

        const globalOn = t => t >= TOG_AT + .03;
        r.showA = flips(t => !globalOn(t) || t >= PICK_AT + .04 || inside(at(t), F1));
        r.showB = flips(t => !globalOn(t) || inside(at(t), F2));
        r.titleRowA = spans(D, t => inside(at(t), { x: F1.x, y: F1.y, w: F1.w, h: TITLE_H }));
        return r;
    }

    // Title on hover: the glass (and its rim and shadow) starts plate_top below the window top;
    // the title row and the icons keep their places.
    function drawFence(f, plate, title, pill) {
        const top = TITLE_H * (1 - plate);
        put(f.n, f.x, f.y + top);
        size(f.n, f.w, f.h - top);
        f.body.style.top = TITLE_H - top + 'px';
        f.bar.style.top = -top + 'px';
        f.bar.style.opacity = title;
        f.pill.style.opacity = pill;
    }

    // The page's scrollbar thumb: 12 px gutter, 4 px border, 40 px minimum.
    function drawThumb(n, pg, viewH) {
        const h = Math.max(40, viewH * viewH / pg.contentH);
        const y = (viewH - h) * pg.scroll / (pg.contentH - viewH);
        n.style.height = h.toFixed(1) + 'px';
        n.style.transform = `translateY(${(y + 8 * (1 - pg.enter)).toFixed(2)}px)`;
        n.style.opacity = pg.enter;
    }

    function render(t, r, { looped }) {
        r.scene.style.opacity = loopFade(t, D, looped);
        const p = at(t);

        // settings: wheel down to 标题栏与标签页, the switch, then the 栅栏 page
        r.gen.scroll = SCROLL * ramp(t, SCROLL_A, SCROLL_B, E.out);
        r.fen.scroll = FEN_SCROLL * ramp(t, FEN_SCROLL_A, FEN_SCROLL_B, E.out);
        const page = SM.drawNav(r.w, t, [[0, 'general'], [NAV_AT + .05, 'fences']], [], p);
        drawThumb(r.thumb, page === 'general' ? r.gen : r.fen, r.w.mainH);
        SM.drawToggle(r.toggles[TARGET], t >= TOG_AT);
        const open = t >= SEL_AT && t < PICK_AT;
        SM.drawSelect(r.mode, t >= PICK_AT ? OPTIONS[1] : OPTIONS[0], p, open);
        SM.drawPopup(r.pop, t, POP.x, POP.y, SEL_AT + .02, PICK_AT, p, OPTIONS[0]);

        // fences: glass top edge 167 ms decelerate, title 83 ms linear
        drawFence(r.A, tween(t, r.showA, PLATE_S, E.out), tween(t, r.showA, TITLE_S, E.lin), spanFade(t, r.titleRowA));
        drawFence(r.B, tween(t, r.showB, PLATE_S, E.out), tween(t, r.showB, TITLE_S, E.lin), 0);

        drawPointer(r.ptr, t, p, { clicks: CLICKS, chips: CHIPS, at });
    }

    PM.register('title-hover', { duration: D, poster: 3.6, build, render });
})();
