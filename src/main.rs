//! PC Care - device health (Rust / Win32). Section 1 of the PC Care tool: devices only.
#![windows_subsystem = "windows"]

mod devices;
mod util;

use native_windows_gui as nwg;
use std::cell::RefCell;
use std::rc::Rc;

const COLUMNS: [(&str, i32); 5] = [
    ("الجهاز / Device", 300),
    ("الحالة / Status", 190),
    ("إصدار الدرايفر / Driver version", 170),
    ("التاريخ / Date", 100),
    ("الشركة / Company", 210),
];

struct App {
    window: nwg::Window,
    title: nwg::Label,
    refresh: nwg::Button,
    only_problems: nwg::CheckBox,
    list: nwg::ListView,
    status: nwg::Label,
    data: RefCell<Vec<devices::Device>>,
    last_scan: RefCell<String>,
}

impl App {
    fn layout(&self) {
        let mut w: i32 = 1000;
        let mut h: i32 = 600;
        if let Some(hwnd) = self.window.handle.hwnd() {
            let mut rc: winapi::shared::windef::RECT = unsafe { std::mem::zeroed() };
            unsafe { winapi::um::winuser::GetClientRect(hwnd, &mut rc) };
            if rc.right > 0 && rc.bottom > 0 {
                w = rc.right - rc.left;
                h = rc.bottom - rc.top;
            }
        }
        let m = 12i32;
        let btn_w = 160i32;
        let chk_w = 250i32;
        self.title.set_position(m, 14);
        self.title.set_size((w - 2 * m - btn_w - chk_w - 20).max(120) as u32, 26);
        self.refresh.set_position(w - m - btn_w, 10);
        self.refresh.set_size(btn_w as u32, 34);
        self.only_problems
            .set_position(w - m - btn_w - 12 - chk_w, 16);
        self.only_problems.set_size(chk_w as u32, 24);
        self.list.set_position(m, 56);
        self.list
            .set_size((w - 2 * m).max(300) as u32, (h - 56 - 38).max(120) as u32);
        self.status.set_position(m, h - 28);
        self.status.set_size((w - 2 * m).max(300) as u32, 22);
    }

    fn scan(&self) {
        self.status
            .set_text("جاري فحص الأجهزة… / Scanning devices…");
        let found = devices::enumerate();
        *self.last_scan.borrow_mut() = now_hms();
        *self.data.borrow_mut() = found;
        self.fill();
    }

    fn fill(&self) {
        self.list.clear();
        let only = self.only_problems.check_state() == nwg::CheckBoxState::Checked;
        let data = self.data.borrow();
        let mut row: i32 = 0;
        for d in data.iter() {
            if only && d.ok() {
                continue;
            }
            let cells = [
                d.name.clone(),
                d.status_text(),
                d.version.clone(),
                d.date.clone(),
                d.vendor.clone(),
            ];
            for (col, text) in cells.iter().enumerate() {
                self.list.insert_item(nwg::InsertListViewItem {
                    index: Some(row),
                    column_index: col as i32,
                    text: Some(text.clone()),
                    ..Default::default()
                });
            }
            row += 1;
        }
        let total = data.len();
        let problems = data.iter().filter(|d| !d.ok()).count();
        let example = match data.iter().find(|d| !d.ok()) {
            Some(d) => format!(" · {} : {}", d.name, d.reason()),
            None => String::new(),
        };
        self.status.set_text(&format!(
            "{} جهاز · {} محتاج تدخل · المعروض {} · آخر فحص {}{}",
            total,
            problems,
            row,
            self.last_scan.borrow(),
            example
        ));
    }
}

/// Force the ListView column-header band to be visible.
fn show_list_header(list: &nwg::ListView) {
    use winapi::um::winuser::{
        GetWindowLongW, SendMessageW, SetWindowLongW, SetWindowPos, ShowWindow, GWL_STYLE,
        SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOW,
    };
    const LVS_NOCOLUMNHEADER: i32 = 0x0800;
    const LVM_GETHEADER: u32 = 0x1000 + 31;
    if let Some(hwnd) = list.handle.hwnd() {
        unsafe {
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            if style & LVS_NOCOLUMNHEADER != 0 {
                SetWindowLongW(hwnd, GWL_STYLE, style & !LVS_NOCOLUMNHEADER);
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
                );
            }
            let header =
                SendMessageW(hwnd, LVM_GETHEADER, 0, 0) as winapi::shared::windef::HWND;
            if !header.is_null() {
                ShowWindow(header, SW_SHOW);
            }
        }
    }
}

fn now_hms() -> String {
    let mut st: winapi::um::minwinbase::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { winapi::um::sysinfoapi::GetLocalTime(&mut st) };
    format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
}

fn build_app() -> Result<Rc<App>, nwg::NwgError> {
    let mut font = nwg::Font::default();
    let _ = nwg::Font::builder()
        .family("Segoe UI")
        .size(18)
        .build(&mut font);
    nwg::Font::set_global_default(Some(font));

    let mut window = nwg::Window::default();
    nwg::Window::builder()
        .flags(
            nwg::WindowFlags::MAIN_WINDOW
                | nwg::WindowFlags::VISIBLE
                | nwg::WindowFlags::MINIMIZE_BOX,
        )
        .size((1040, 640))
        .position((120, 90))
        .title("PC Care — فحص الأجهزة / Device health")
        .build(&mut window)?;

    let mut title = nwg::Label::default();
    nwg::Label::builder()
        .parent(&window)
        .text("PC Care — قسم الأجهزة / Devices")
        .size((560, 26))
        .position((12, 14))
        .build(&mut title)?;

    let mut refresh = nwg::Button::default();
    nwg::Button::builder()
        .parent(&window)
        .text("تحديث / Refresh")
        .size((160, 34))
        .position((860, 10))
        .build(&mut refresh)?;

    let mut only_problems = nwg::CheckBox::default();
    nwg::CheckBox::builder()
        .parent(&window)
        .text("المشاكل فقط / Problems only")
        .size((250, 24))
        .position((600, 16))
        .check_state(nwg::CheckBoxState::Unchecked)
        .build(&mut only_problems)?;

    let mut list = nwg::ListView::default();
    nwg::ListView::builder()
        .parent(&window)
        .flags(
            nwg::ListViewFlags::VISIBLE
                | nwg::ListViewFlags::TAB_STOP
                | nwg::ListViewFlags::SINGLE_SELECTION
                | nwg::ListViewFlags::ALWAYS_SHOW_SELECTION,
        )
        .ex_flags(nwg::ListViewExFlags::GRID | nwg::ListViewExFlags::FULL_ROW_SELECT)
        .list_style(nwg::ListViewStyle::Detailed)
        .size((1000, 520))
        .position((12, 56))
        .build(&mut list)?;

    for (i, (name, width)) in COLUMNS.iter().enumerate() {
        list.insert_column(nwg::InsertListViewColumn {
            index: Some(i as i32),
            fmt: None,
            width: Some(*width),
            text: Some((*name).to_string()),
        });
    }
    // The header band of a report-mode ListView is a separate control. Make sure it
    // is actually shown (it is not drawn at all when LVS_NOCOLUMNHEADER is in the style).
    show_list_header(&list);

    let mut status = nwg::Label::default();
    nwg::Label::builder()
        .parent(&window)
        .text("")
        .size((1000, 22))
        .position((12, 600))
        .build(&mut status)?;

    Ok(Rc::new(App {
        window,
        title,
        refresh,
        only_problems,
        list,
        status,
        data: RefCell::new(Vec::new()),
        last_scan: RefCell::new(String::new()),
    }))
}

fn main() {
    nwg::init().expect("failed to init native windows gui");

    let app = match build_app() {
        Ok(a) => a,
        Err(e) => {
            nwg::modal_error_message(
                &nwg::Window::default(),
                "PC Care",
                &format!("فشل بناء الواجهة / UI build failed: {:?}", e),
            );
            return;
        }
    };

    let weak = Rc::downgrade(&app);
    let handler = move |evt, _evt_data, handle| {
        if let Some(app) = weak.upgrade() {
            match evt {
                nwg::Event::OnButtonClick => {
                    if handle == app.refresh.handle {
                        app.scan();
                    } else if handle == app.only_problems.handle {
                        app.fill();
                    }
                }
                nwg::Event::OnWindowClose => {
                    if handle == app.window.handle {
                        nwg::stop_thread_dispatch();
                    }
                }
                nwg::Event::OnResize => {
                    if handle == app.window.handle {
                        app.layout();
                    }
                }
                _ => {}
            }
        }
    };
    nwg::full_bind_event_handler(&app.window.handle, handler);

    app.layout();
    app.scan();
    nwg::dispatch_thread_events();
}
