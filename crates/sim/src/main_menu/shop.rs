//! The Item Shop (menu module 0xd, c5a844: update 8d9600, draw 8d9aa0, open 8d9ad0 (the shop's number), close
//! 8d9ae0), menu mode 0x4002_00nn: the only module of its menu (8aa780 starts no top menu).
//!
//! A bar (Buy, Sell, Exit: mmain_txt 0x16–0x18) over the shop's list (TkMenuCtrlSelFileWindow: the items with
//! their prices, greyed when they cannot be bought) or the items held (the two-column list 8d0eb0, a place a
//! slot). An item picked goes to the count window (8d9bd0 / 8d9e20: right and left one, up and down ten), which
//! buys or sells on confirm; an item that cannot be bought says why (the message window 8e33a0: not enough gil,
//! or no room). Trace: re/spec/shops.md.

use super::equip::YesNo;
use super::items::{BarView, bar_layout, item_icon_name, line_frame};
use super::overdrive::OdList;
use super::widgets::{CommandBar, FileList, Underline, WindowAsk};
use super::{HelpRef, pad, sound};
use crate::battle::menu::MenuPad;
use crate::items::{ITEM_SLOTS, ItemTables, offset};

/// The bar's texts and helps (mmain_txt): Buy, Sell, Exit.
const BAR: [u8; 3] = [0x16, 0x17, 0x18];
/// The messages (mmain_txt): no room for more, not enough gil.
const NO_ROOM: u32 = 0x19;
const NO_GIL: u32 = 0x1a;
/// The sound of a purchase or a sale.
const PAID: u32 = 0xe;
/// The rows the lists show.
const VISIBLE: u16 = 10;

/// What the shop asks of the menu.
#[derive(Debug, Clone, PartialEq)]
pub enum ShopAsk {
    Play(u32),
    Help(Option<HelpRef>),
    End,
}

/// A count window (8da860 buying, 8daa00 selling).
#[derive(Debug, Clone, PartialEq)]
pub struct Count {
    state: u8,
    /// +0x45: 1 done, −1 cancelled.
    pub result: i8,
    /// +0x48: how many.
    pub n: i16,
    /// +0x5c the item, +0x60 its price (the sale's), +0x64 how many are held, +0x68 the gil, at its opening.
    pub item: u16,
    pub price: i32,
    pub held: i32,
    pub gil: i32,
    pub selling: bool,
}

impl Count {
    fn new(item: u16, price: i32, save: &[u8], selling: bool) -> Count {
        Count {
            state: 0,
            result: 0,
            n: 1,
            item,
            price,
            held: i32::from(crate::items::item_count(save, item)),
            gil: crate::items::gil(save),
            selling,
        }
    }

    /// 8d9bd0 (buying: at most what the gil pays for, and room up to 99) / 8d9e20 (selling: at most those held).
    fn update(&mut self, input: &MenuPad, save: &mut [u8], out: &mut Vec<ShopAsk>) {
        let most = if self.selling {
            self.held
        } else {
            let can = crate::items::gil(save) / self.price.max(1);
            if self.held + can > 99 { 99 - self.held } else { can }
        };
        let (rep, trg) = (input.repeat, input.pressed);
        let n = i32::from(self.n);
        let mut state = self.state;
        loop {
            match state {
                0 => {
                    self.state = 1;
                    return;
                }
                1 => state = 2,
                2 => {
                    self.state = 3;
                    state = 3;
                }
                3 => {
                    if trg & pad::CONFIRM != 0 {
                        state = 4;
                        continue;
                    }
                    if trg & pad::CANCEL != 0 {
                        state = 6;
                        continue;
                    }
                    let mut play = || out.push(ShopAsk::Play(sound::MOVE));
                    if rep & pad::DOWN != 0 {
                        if n >= 2 {
                            play();
                            self.n = (n - 10).max(1) as i16;
                        }
                    } else if rep & pad::UP == 0 {
                        if rep & pad::LEFT != 0 {
                            if n >= 2 {
                                play();
                                self.n -= 1;
                            }
                        } else if rep & pad::RIGHT != 0 && n < most {
                            play();
                            self.n += 1;
                        }
                    } else if n < most {
                        play();
                        self.n = (n + 10).min(most) as i16;
                    }
                    return;
                }
                4 => {
                    // MsSaveItemUse and MsPayGIL.
                    self.result = 1;
                    out.push(ShopAsk::Play(PAID));
                    let (sign, n) = (if self.selling { -1 } else { 1 }, i32::from(self.n));
                    crate::items::add_item(save, self.item, sign * n);
                    crate::items::add_gil(save, -sign * n * self.price);
                    self.state = 5;
                    return;
                }
                6 => {
                    self.result = -1;
                    out.push(ShopAsk::Play(sound::BACK));
                    self.state = 7;
                    return;
                }
                _ => return,
            }
        }
    }
}

/// The Item Shop module.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemShop {
    state: u8,
    /// [0186ac20] the shop, its items ([0186ac24] their count).
    pub shop: u16,
    pub items: Vec<u16>,
    pub bar: Option<CommandBar>,
    pub bar_line: Underline,
    /// [0186ac34] the buy list, [0186ac38] the sell list and its entries (DAT 1597770: an item held a slot,
    /// none for an empty one).
    pub buy: Option<FileList>,
    pub sell: Option<OdList>,
    pub sell_items: Vec<Option<u16>>,
    /// [0186ac3c] / [0186ac40] the count windows, [023cc120] the message.
    pub count: Option<Count>,
    pub message: Option<YesNo>,
    /// The price rate ([01326b6c], percent).
    pub rate: i32,
}

impl ItemShop {
    /// 8d9ad0: the shop's number.
    pub fn open(shop: u16, rate: i32) -> ItemShop {
        ItemShop {
            state: 0,
            rate,
            shop,
            items: Vec::new(),
            bar: None,
            bar_line: Underline::default(),
            buy: None,
            sell: None,
            sell_items: Vec::new(),
            count: None,
            message: None,
        }
    }

    /// 8dab30: an item may be bought (its price within the gil, fewer than 99 held).
    fn buyable(t: &ItemTables, save: &[u8], rate: i32, id: u16) -> bool {
        crate::items::item_count(save, id) < 99 && t.item_buy_price(id, rate) <= crate::items::gil(save)
    }

    /// 8c2390(7): the items held, a place a slot (every one may be sold).
    fn sell_entries(save: &[u8]) -> Vec<Option<u16>> {
        (0..ITEM_SLOTS)
            .map(|i| {
                let id = super::u16_at(save, offset::ITEM_IDS + i * 2);
                (super::u8_at(save, offset::ITEM_COUNTS + i) != 0).then_some(id)
            })
            .collect()
    }

    fn sell_list(&mut self, save: &[u8]) {
        self.sell_items = Self::sell_entries(save);
        let mut w = OdList::new(false, self.sell_items.len() as u16);
        w.result = 0;
        w.visible = VISIBLE;
        w.sounds = false;
        w.pickable = Some(self.sell_items.iter().map(Option::is_some).collect());
        self.sell = Some(w);
    }

    /// The window of update group 0 (the count window), before the module.
    pub fn windows_first(&mut self, input: &MenuPad, save: &mut [u8], out: &mut Vec<ShopAsk>) {
        if let Some(w) = self.count.as_mut() {
            w.update(input, save, out);
        }
    }

    /// 8d9600.
    pub fn update(&mut self, t: &ItemTables, save: &mut [u8], out: &mut Vec<ShopAsk>) {
        let rate = self.rate;
        loop {
            match self.state {
                // The reads of set 0x2f's files 1 and 3 (a frame each, then the frame they end).
                0 | 1 => {
                    self.state = 2;
                    return;
                }
                2 => {
                    self.state = 3;
                    return;
                }
                3 | 4 => {
                    // 8db440, 8da7a0: the shop's items, the bar.
                    self.items = t.item_shop(self.shop);
                    let mut bar = CommandBar::new(3, crate::ui2d::hd_to_ps2_x(1180.0).trunc() as i16, 2);
                    bar.x = crate::ui2d::hd_to_ps2_x(210.0).trunc() as i16;
                    bar.y = crate::ui2d::hd_to_ps2_y(156.0).trunc() as i16;
                    bar.h = crate::ui2d::hd_to_ps2_y(54.0).trunc() as i16;
                    self.bar = Some(bar);
                    self.buy = None;
                    self.sell = None;
                    self.state = 7;
                }
                6 => {
                    if let Some(b) = self.bar.as_mut() {
                        b.again();
                    }
                    self.state = 7;
                }
                5 => self.state = 7,
                7 => {
                    let Some(b) = self.bar.clone() else { return };
                    match b.cursor {
                        0 => {
                            if self.buy.is_none() {
                                // 8da8f0: waiting (+0x45 −1) until it is restarted.
                                let mut w = FileList::new(self.items.len() as u16, VISIBLE, 1);
                                w.result = -1;
                                self.buy = Some(w);
                            }
                            self.sell = None;
                        }
                        1 => {
                            if self.sell.is_none() {
                                self.sell_list(save);
                            }
                            self.buy = None;
                        }
                        _ => {}
                    }
                    if b.result < 0 {
                        self.state = 0x1e;
                        continue;
                    }
                    if b.result == 0 {
                        return;
                    }
                    self.state = match b.cursor {
                        0 => 8,
                        1 => 0x13,
                        _ => 0x1e,
                    };
                    if self.state != 0x1e {
                        return;
                    }
                }
                8 | 9 => {
                    if let Some(w) = self.buy.as_mut() {
                        w.state = 1;
                    }
                    self.state = 10;
                    return;
                }
                10 => {
                    let Some(w) = self.buy.as_ref() else { return };
                    if w.result < 0 {
                        self.state = 0xc;
                        return;
                    }
                    if w.result == 0 {
                        return;
                    }
                    let id = self.items.get(w.cursor.max(0) as usize).copied().unwrap_or(0);
                    if Self::buyable(t, save, rate, id) {
                        out.push(ShopAsk::Play(sound::MOVE));
                        self.state = 0xf;
                        return;
                    }
                    out.push(ShopAsk::Play(sound::REFUSED));
                    self.state = 0xd;
                }
                0xc | 0x17 => {
                    self.state = 6;
                    return;
                }
                0xd => {
                    let id = self.buy.as_ref().and_then(|w| self.items.get(w.cursor.max(0) as usize));
                    let held = id.map_or(0, |&id| crate::items::item_count(save, id));
                    self.message = Some(YesNo::new(if held < 99 { NO_GIL } else { NO_ROOM }));
                    self.state = 0xe;
                    return;
                }
                0xe => {
                    if self.message.as_ref().is_none_or(|m| m.result == 0) {
                        return;
                    }
                    // 8e2de0.
                    self.message = None;
                    self.state = 9;
                    return;
                }
                0xf => {
                    // 8da860.
                    let id = self.buy.as_ref().and_then(|w| self.items.get(w.cursor.max(0) as usize));
                    let id = id.copied().unwrap_or(0);
                    self.count = Some(Count::new(id, t.item_buy_price(id, rate), save, false));
                    self.state = 0x10;
                    return;
                }
                0x10 | 0x1b => {
                    let Some(c) = self.count.as_ref() else { return };
                    if c.result == 0 {
                        return;
                    }
                    let sold = c.result > 0 && self.state == 0x1b;
                    // 8d9b10 / 8d9bb0.
                    self.count = None;
                    if self.state == 0x10 {
                        self.state = 9;
                        return;
                    }
                    if sold {
                        // 8c2360(7): the list again (its place kept).
                        self.sell_items = Self::sell_entries(save);
                        if let Some(w) = self.sell.as_mut() {
                            w.count = self.sell_items.len() as u16;
                            w.pickable = Some(self.sell_items.iter().map(Option::is_some).collect());
                        }
                    }
                    self.state = 0x14;
                    return;
                }
                0x13 | 0x14 => {
                    if let Some(w) = self.sell.as_mut() {
                        w.again();
                    }
                    self.state = 0x15;
                    return;
                }
                0x15 => {
                    let Some(w) = self.sell.as_ref() else { return };
                    if w.result < 0 {
                        self.state = 0x17;
                        return;
                    }
                    if w.result == 0 {
                        return;
                    }
                    out.push(ShopAsk::Play(sound::MOVE));
                    self.state = 0x1a;
                    return;
                }
                0x1a => {
                    // 8daa00.
                    let id = self.sell.as_ref().and_then(|w| self.sell_items.get(w.cursor.max(0) as usize));
                    let id = id.copied().flatten().unwrap_or(0);
                    self.count = Some(Count::new(id, t.item_sell_price(id), save, true));
                    self.state = 0x1b;
                    return;
                }
                0x1e => {
                    self.buy = None;
                    self.sell = None;
                    self.state = 0x1f;
                    return;
                }
                0x1f => {
                    self.state = 0x20;
                    return;
                }
                0x20 => {
                    // 8e36f0 and the module's end.
                    self.bar = None;
                    self.state = 0x21;
                    out.push(ShopAsk::End);
                    return;
                }
                _ => return,
            }
        }
    }

    /// The windows of update group 1 (the bar, the lists, the message), after the module.
    pub fn windows_after(&mut self, input: &MenuPad, out: &mut Vec<ShopAsk>) {
        let mut asks = Vec::new();
        if let Some(w) = self.bar.as_mut() {
            w.update(input, &|_| true, 0, &mut asks);
            let help = Some(HelpRef::Command(BAR[w.cursor.clamp(0, 2) as usize]));
            relay(asks.drain(..), help, out);
        }
        let chosen = self.bar.as_ref().is_some_and(|b| b.result >= 1);
        if let Some(w) = self.buy.as_mut()
            && chosen
        {
            // 8d9da0: the list, then its item's help.
            w.update(input, &mut asks);
            relay(asks.drain(..), None, out);
            let id = self.items.get(w.cursor.max(0) as usize).copied();
            out.push(ShopAsk::Help(id.map(HelpRef::Item)));
        }
        if let Some(w) = self.sell.as_mut()
            && chosen
        {
            w.update(input, &mut asks);
            let id = self.sell_items.get(w.cursor.max(0) as usize).copied().flatten();
            relay(asks.drain(..), Some(id.map_or(HelpRef::Command(BAR[1]), HelpRef::Item)), out);
        }
        if let Some(w) = self.message.as_mut() {
            w.update(input, &mut asks);
            relay(asks.drain(..), None, out);
        }
        if let Some(b) = &self.bar {
            line_frame(&mut self.bar_line, b, bar_layout(b).map(|l| l.0));
        }
    }

    /// What the shop shows.
    pub fn view(
        &self,
        t: &ItemTables,
        items: &aerugo_formats::KernelTable,
        text: &dyn Fn(u32) -> Vec<u8>,
        save: &[u8],
    ) -> ShopView {
        let rate = self.rate;
        let bar = self.bar.as_ref().and_then(|b| {
            let entries = BAR.iter().map(|&n| (text(u32::from(n)), true)).collect();
            super::items::bar_view(b, entries, self.bar_line)
        });
        let row = |id: u16| {
            let (icon, name) = item_icon_name(items, id);
            ShopRow { icon, name, held: i32::from(crate::items::item_count(save, id)) }
        };
        ShopView {
            bar: bar.clone(),
            bar_result: self.bar.as_ref().map_or(0, |b| b.result),
            bar_cursor: self.bar.as_ref().map_or(0, |b| b.cursor),
            buy: self.buy.as_ref().map(|w| BuyView {
                rows: self
                    .items
                    .iter()
                    .map(|&id| (row(id), t.item_buy_price(id, rate), Self::buyable(t, save, rate, id)))
                    .collect(),
                top: w.top,
                next_top: w.next_top,
                scroll: w.scroll,
                cursor: w.cursor,
                result: w.result,
            }),
            sell: self.sell.as_ref().map(|w| super::items::ListView {
                kind: 0,
                entries: self
                    .sell_items
                    .iter()
                    .map(|e| {
                        e.map(|id| {
                            let r = row(id);
                            super::items::ListEntryView {
                                icon: r.icon,
                                name: r.name,
                                count: Some(r.held.clamp(0, 99) as u8),
                                enabled: true,
                            }
                        })
                    })
                    .collect(),
                top: w.top,
                next_top: w.next_top,
                scroll: w.scroll,
                visible: w.visible,
                rows: w.count.div_ceil(2),
                cursor: w.cursor,
                columns: [0; 4],
                picked: [0; 4],
                picks: 1,
                result: w.result,
                count: i32::from(w.count),
                low: false,
            }),
            count: self.count.as_ref().map(|c| CountView {
                item: row(c.item),
                n: i32::from(c.n),
                total: if c.selling { c.held - i32::from(c.n) } else { c.held + i32::from(c.n) },
                price: if c.selling { -c.price } else { c.price },
                gil: c.gil,
                selling: c.selling,
            }),
            message: self.message.as_ref().map(|m| super::equip::YesNoView {
                text: text(m.text),
                yes: Vec::new(),
                no: Vec::new(),
                cursor: m.cursor,
                choices: false,
                lower: m.lower as f32,
            }),
        }
    }
}

fn relay(asks: impl Iterator<Item = WindowAsk>, help: Option<HelpRef>, out: &mut Vec<ShopAsk>) {
    for a in asks {
        match a {
            WindowAsk::Play(n) => out.push(ShopAsk::Play(n)),
            WindowAsk::Help => out.push(ShopAsk::Help(help)),
            WindowAsk::Turn(_) => {}
        }
    }
}

/// An item as the shop shows it: its icon, name, and how many are held.
#[derive(Debug, Clone, PartialEq)]
pub struct ShopRow {
    pub icon: u8,
    pub name: Vec<u8>,
    pub held: i32,
}

/// The buy list: its rows (the item, its price, whether it may be bought).
#[derive(Debug, Clone, PartialEq)]
pub struct BuyView {
    pub rows: Vec<(ShopRow, i32, bool)>,
    pub top: i16,
    pub next_top: i16,
    pub scroll: i32,
    pub cursor: i16,
    pub result: i8,
}

/// A count window: the item, the count, the total held after, the price (negative selling), the gil.
#[derive(Debug, Clone, PartialEq)]
pub struct CountView {
    pub item: ShopRow,
    pub n: i32,
    pub total: i32,
    pub price: i32,
    pub gil: i32,
    pub selling: bool,
}

/// What the Item Shop shows.
#[derive(Debug, Clone, PartialEq)]
pub struct ShopView {
    pub bar: Option<BarView>,
    pub bar_result: i8,
    pub bar_cursor: i16,
    pub buy: Option<BuyView>,
    pub sell: Option<super::items::ListView>,
    pub count: Option<CountView>,
    pub message: Option<super::equip::YesNoView>,
}

mod paint {
    use super::super::draw::Draw;
    use super::{BuyView, CountView, ShopRow, ShopView};
    use crate::menu_text::{colour, digits};
    use crate::ui2d::{hd_to_ps2_x as hx, hd_to_ps2_y as hy};

    const PLAIN: u32 = 0x8080_8080;
    const NUMBER: u8 = 0x25;
    /// The coin's part of the icon sheet (TOMkpShapeXYWHUV 200).
    const COIN: [f32; 4] = [0.484_375, 0.586_914_06, 0.564_453_1, 0.666_992_2];

    impl Draw<'_, '_> {
        /// The Item Shop's windows: the bar, the list shown, the count window, the message.
        pub(in super::super) fn item_shop(&mut self, v: &ShopView) {
            if let Some(b) = &v.bar {
                self.command_bar(b, false);
            }
            if let Some(l) = &v.buy {
                self.buy_list(v, l);
            }
            if let Some(l) = &v.sell {
                // 8da470: as the Items list (its hand only while the bar has chosen Buy or Sell).
                self.list_window(l, if v.bar_result > 0 && v.bar_cursor != 2 { 0 } else { 2 });
            }
            if let Some(c) = &v.count {
                let at = if c.selling { [hx(656.0), hy(436.0)] } else { [hx(680.0), hy(435.0)] };
                self.count_window(c, at);
            }
            if let Some(m) = &v.message {
                self.yes_no(m);
            }
            self.c.finish();
        }

        /// DrawCrossMenuIconItemName: the icon and the name (greyed).
        fn item_name(&mut self, r: &ShopRow, x: f32, y: f32, grey: bool) {
            self.icon(r.icon, [x + hx(180.0), y + hy(7.0), hx(38.0), hy(46.0)], PLAIN);
            self.c.finish();
            let col = if grey { colour::GREY } else { colour::WHITE };
            self.f.text_shadowed(self.c, &r.name, [x + hx(240.0), y + hy(8.0)], col, 0.78);
        }

        /// A count centred on `x` (905230 / 905550, 0.68).
        fn centred(&mut self, n: i32, x: f32, y: f32) {
            let n = digits(n);
            let w = self.f.width(&n, 0.68);
            self.f.text(self.c, &n, [x - w * 0.5, y], colour::WHITE, 0.68);
        }

        /// TkMn2BuySellWindow (8da050).
        fn buy_list(&mut self, v: &ShopView, l: &BuyView) {
            self.rules(2);
            self.plate(2, [hx(970.0), hy(876.0), hx(740.0), hy(48.0)]);
            self.title_picture(9, [hx(1125.0), hy(882.0), hx(430.0), hy(36.0)]);
            self.plate(5, [hx(970.0), hy(934.0), hx(740.0), hy(60.0)]);
            self.shape(200, [hx(1306.0), hy(933.0), hx(68.0), hy(68.0)], COIN, PLAIN, PLAIN);
            self.c.finish();
            if l.result >= 0
                && let Some((r, _, _)) = l.rows.get(l.cursor.max(0) as usize)
            {
                self.centred(r.held, hx(1339.0), hy(948.0));
            }
            let rows = |d: &mut Self, top: i16, mut y: f32| {
                for i in 0..10 {
                    d.buy_row(l, hx(210.0), y, i + i32::from(top));
                    y += hy(77.0);
                }
            };
            let y0 = hy(240.0);
            if l.top == l.next_top {
                rows(self, l.top, y0);
            } else {
                let h = (hy(77.0) * 10.0 + hy(10.0)).trunc() as i32;
                let y = (y0 - hy(5.0)).trunc() as i32;
                self.list_clip(y, h, 1, l.scroll);
                rows(self, l.top, -32.0);
                let y1 = y0 - hy(77.0) * 10.0 * l.scroll as f32 / 4096.0;
                self.list_clip(y, h, 2, l.scroll);
                rows(self, l.next_top, y1);
            }
            self.c.set_window_scissor();
            if v.bar_result > 0 && v.bar_cursor != 2 {
                // 8dab70.
                self.hand(hx(390.0), hy(252.0) + hy(77.0) * f32::from(l.cursor - l.top));
            }
            self.scroll_bar([hx(955.0), hy(240.0), hx(10.0), hy(760.0)], l.top, 10, l.rows.len() as u16);
            self.c.finish();
        }

        /// 8dac70: a row: its plate, the price's plate and the price, the item.
        fn buy_row(&mut self, l: &BuyView, x: f32, y: f32, i: i32) {
            let Some((r, price, buyable)) = l.rows.get(i.max(0) as usize).filter(|_| i >= 0) else { return };
            self.plate(5, [x, y, hx(740.0), hy(60.0)]);
            self.shape(
                -1,
                [x + hx(460.0), y + hy(3.0), hx(250.0), hy(54.0)],
                [1515.0, 170.0, 1715.0, 228.0],
                PLAIN,
                0x0080_8080,
            );
            self.c.finish();
            let p = digits(*price);
            self.f.text_shadowed(
                self.c,
                &p,
                [x + hx(686.0) - self.f.width(&p, 0.78), y + hy(9.0)],
                NUMBER,
                0.78,
            );
            self.item_name(r, x, y, !buyable);
            self.c.finish();
        }

        /// 8bf170: the count window.
        fn count_window(&mut self, c: &CountView, [x, y]: [f32; 2]) {
            let total = c.n * c.price;
            self.plate(10, [x, y, hx(560.0), hy(316.0)]);
            self.shaded_box([x + hx(10.0), y + hy(10.0), hx(540.0), hy(296.0)], 0x40ff_ffff, 0x40ff_ffff);
            self.plate(5, [x + hx(10.0), y + hy(10.0), hx(540.0), hy(60.0)]);
            self.c.finish();
            self.item_name(&c.item, x - hx(85.0), y + hy(10.0), false);
            self.shape(200, [x + hx(112.0), y + hy(76.0), hx(72.0), hy(72.0)], COIN, PLAIN, PLAIN);
            self.shape(200, [x + hx(377.0), y + hy(76.0), hx(72.0), hy(72.0)], COIN, PLAIN, PLAIN);
            self.shape(
                200,
                [x + hx(244.0), y + hy(90.0), hx(73.0), hy(44.0)],
                [0.717_773_44, 0.013_671_875, 0.789_062_5, 0.056_640_625],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
            self.centred(c.n, x + hx(147.0), y + hy(93.0));
            self.centred(c.total, x + hx(412.0), y + hy(93.0));
            self.plate(2, [x + hx(12.0), y + hy(148.0), hx(534.0), hy(60.0)]);
            self.title_picture(0x14, [x + hx(64.0), y + hy(160.0), hx(430.0), hy(36.0)]);
            self.c.finish();
            self.button_data([x + hx(22.0), y + hy(212.0), hx(522.0), hy(32.0)], total.abs());
            self.button_data(
                [x + hx(22.0), y + hy(263.0), hx(522.0), hy(32.0)],
                (c.gil - total).min(999_999_999),
            );
            self.c.finish();
        }
    }
}
