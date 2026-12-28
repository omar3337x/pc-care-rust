//! PC Care - device health (Rust / Win32). Tabs: devices, health, maintenance, report.
//! v1.1.0: tabbed UI, coloured status dots, search, column sorting, CSV export.
#![windows_subsystem = "windows"]

mod devices;
mod util;

use native_windows_gui as nwg;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const COLUMNS: [(&str, i32); 5] = [
    ("الجهاز / Device", 300),
    ("الحالة / Status", 200),
    ("إصدار الدرايفر / Version", 180),
    ("التاريخ / Date", 100),
    ("الشركة / Company", 170),
];

const TABS: [(&str, &str); 4] = [
    ("devices", "الأجهزة / Devices"),
    ("health", "الصحة / Health"),
    ("maint", "الصيانة / Maintenance"),
    ("report", "التقرير / Report"),
];

const PLACEHOLDER: [&str; 4] = [
    "",
    "قسم الصحة / Health — جاي في v1.2.0 (هارد، بطارية، رام، أعطال)",
    "قسم الصيانة / Maintenance — جاي في v1.3.0 (تنظيف وإصلاح Windows Update)",
    "قسم التقرير / Report — جاي في v1.5.0 (تصدير HTML)",
];

struct App {
    window: nwg::Window,
    title: nwg::Label,
    tabs: Vec<nwg::Button>,
    placeholder: nwg::Label,
    search_label: nwg::Label,
    search: nwg::TextInput,
    csv: nwg::Button,
    refresh: nwg::Button,
    only_problems: nwg::CheckBox,
    list: nwg::ListView,
    headers: Vec<nwg::Label>,
    status: nwg::Label,
    images: RefCell<Option<nwg::ImageList>>,
    data: RefCell<Vec<devices::Device>>,
    last_scan: RefCell<String>,
    active: Cell<usize>,
    sort_col: Cell<usize>,
    sort_asc: Cell<bool>,
    query: RefCell<String>,
}

impl App {
    fn layout(&self) {
        let mut w: i32 = 1080;
        let mut h: i32 = 700;
        if let Some(hwnd) = self.window.handle.hwnd() {
            let mut rc: winapi::shared::windef::RECT = unsafe { std::mem::zeroed() };
            unsafe { winapi::um::winuser::GetClientRect(hwnd, &mut rc) };
            if rc.right > 0 && rc.bottom > 0 {
                w = rc.right - rc.left;
                h = rc.bottom - rc.top;
            }
        }
        let m = 12i32;

        // row 1: title, search, CSV, refresh
        let btn_w = 150i32;
        let csv_w = 140i32;
        let search_w = 230i32;
        self.title.set_position(m, 14);
        self.title.set_size((w - 2 * m - btn_w - csv_w - search_w - 40).max(160) as u32, 26);
        self.refresh.set_position(w - m - btn_w, 10);
        self.refresh.set_size(btn_w as u32, 32);
        self.csv.set_position(w - m - btn_w - 8 - csv_w, 10);
        self.csv.set_size(csv_w as u32, 32);
        self.search.set_position(w - m - btn_w - 8 - csv_w - 8 - search_w, 12);
        self.search.set_size(search_w as u32, 28);
        self.search_label
            .set_position(w - m - btn_w - 8 - csv_w - 8 - search_w - 74, 16);
        self.search_label.set_size(70, 22);

        // row 2: tab strip + problems checkbox
        let tab_y = 50;
        let tab_w = 170i32;
        let tab_h = 34i32;
        for (i, b) in self.tabs.iter().enumerate() {
            b.set_position(m + (i as i32) * (tab_w + 4), tab_y);
            b.set_size(tab_w as u32, tab_h as u32);
        }
        let chk_w = 250i32;
        self.only_problems.set_position(w - m - chk_w, tab_y + 6);
        self.only_problems.set_size(chk_w as u32, 24);

        // placeholder for the not-yet-built sections
        self.placeholder.set_position(m, tab_y + tab_h + 30);
        self.placeholder.set_size((w - 2 * m).max(300) as u32, 28);

        // column titles: kept in step with the real column widths, DPI included
        let header_y = tab_y + tab_h + 10;
        let header_h = 24;
        let scale = self.dpi_scale();
        let mut x = m;
        for (i, (_, width)) in COLUMNS.iter().enumerate() {
            let cw = ((*width as f32) * scale).round() as i32;
            self.list.set_column_width(i, cw as isize);
            if let Some(label) = self.headers.get(i) {
                label.set_position(x, header_y);
                label.set_size(cw as u32, header_h as u32);
            }
            x += cw;
        }

        let list_y = header_y + header_h + 2;
        self.list.set_position(m, list_y);
        self.list
            .set_size((w - 2 * m).max(300) as u32, (h - list_y - 38).max(120) as u32);
        self.status.set_position(m, h - 28);
        self.status.set_size((w - 2 * m).max(300) as u32, 22);
    }

    /// DPI scale of this window (1.0 at 96 dpi).
    fn dpi_scale(&self) -> f32 {
        if let Some(hwnd) = self.window.handle.hwnd() {
            let dpi = unsafe { winapi::um::winuser::GetDpiForWindow(hwnd) };
            if dpi > 0 {
                return dpi as f32 / 96.0;
            }
        }
        1.0
    }

    fn scan(&self) {
        self.status
            .set_text("جاري فحص الأجهزة… / Scanning devices…");
        let found = devices::enumerate();
        *self.last_scan.borrow_mut() = now_hms();
        *self.data.borrow_mut() = found;
        self.fill();
    }

    fn set_tab(&self, idx: usize) {
        let idx = idx.min(TABS.len() - 1);
        self.active.set(idx);
        for (i, b) in self.tabs.iter().enumerate() {
            let name = TABS[i].1;
            if i == idx {
                b.set_text(&format!("▣ {}", name));
            } else {
                b.set_text(name);
            }
        }
        let devices_tab = idx == 0;
        self.list.set_visible(devices_tab);
        for h in &self.headers {
            h.set_visible(devices_tab);
        }
        self.search.set_visible(devices_tab);
        self.search_label.set_visible(devices_tab);
        self.only_problems.set_visible(devices_tab);
        self.csv.set_visible(devices_tab);
        self.placeholder.set_visible(!devices_tab);
        if !devices_tab {
            self.placeholder.set_text(PLACEHOLDER[idx]);
        }
    }

    fn sort_key(&self, d: &devices::Device, col: usize) -> String {
        match col {
            0 => d.name.to_lowercase(),
            1 => format!("{}", d.problem.unwrap_or(0)),
            2 => version_key(&d.version),
            3 => date_key(&d.date),
            4 => d.vendor.to_lowercase(),
            _ => d.name.to_lowercase(),
        }
    }

    fn fill(&self) {
        self.list.clear();
        let only = self.only_problems.check_state() == nwg::CheckBoxState::Checked;
        let q = self.query.borrow().to_lowercase();
        let col = self.sort_col.get();
        let asc = self.sort_asc.get();

        let mut rows: Vec<devices::Device> = self
            .data
            .borrow()
            .iter()
            .filter(|d| !only || !d.ok())
            .filter(|d| {
                q.is_empty()
                    || d.name.to_lowercase().contains(&q)
                    || d.vendor.to_lowercase().contains(&q)
                    || d.status_text().to_lowercase().contains(&q)
            })
            .cloned()
            .collect();

        rows.sort_by(|a, b| {
            let ka = self.sort_key(a, col);
            let kb = self.sort_key(b, col);
            let ord = if col == 1 {
                // problem code: 0 = healthy, so a bigger number is worse
                let na: u32 = ka.parse().unwrap_or(0);
                let nb: u32 = kb.parse().unwrap_or(0);
                nb.cmp(&na)
            } else {
                ka.cmp(&kb)
            };
            let ord = if asc { ord.reverse() } else { ord };
            ord.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        for (row, d) in rows.iter().enumerate() {
            let cells = [
                d.name.clone(),
                d.status_text(),
                d.version.clone(),
                d.date.clone(),
                d.vendor.clone(),
            ];
            for (c, text) in cells.iter().enumerate() {
                self.list.insert_item(nwg::InsertListViewItem {
                    index: Some(row as i32),
                    column_index: c as i32,
                    text: Some(text.clone()),
                    image: if c == 0 {
                        Some(if d.ok() { 0 } else { 1 })
                    } else {
                        None
                    },
                    ..Default::default()
                });
            }
        }

        let total = self.data.borrow().len();
        let problems = self.data.borrow().iter().filter(|d| !d.ok()).count();
        let example = match self.data.borrow().iter().find(|d| !d.ok()) {
            Some(d) => format!(" · {} : {}", d.name, d.reason()),
            None => String::new(),
        };
        self.status.set_text(&format!(
            "{} جهاز · {} محتاج تدخل · المعروض {} · آخر فحص {}{}",
            total,
            problems,
            rows.len(),
            self.last_scan.borrow(),
            example
        ));
        self.mark_sort(col);
    }

    fn mark_sort(&self, col: usize) {
        let arrow = if self.sort_asc.get() { " ▲" } else { " ▼" };
        for (i, label) in self.headers.iter().enumerate() {
            let base = COLUMNS[i].0;
            if i == col {
                label.set_text(&format!("{}{}", base, arrow));
            } else {
                label.set_text(base);
            }
        }
    }

    fn sort_by(&self, col: usize) {
        if self.sort_col.get() == col {
            self.sort_asc.set(!self.sort_asc.get());
        } else {
            self.sort_col.set(col);
            self.sort_asc.set(true);
        }
        self.fill();
    }

    fn export_csv(&self) {
        let mut out = String::from("device,status,driver_version,driver_date,company\r\n");
        for d in self.data.borrow().iter() {
            out.push_str(&format!(
                "{},{},{},{},{}\r\n",
                csv_cell(&d.name),
                csv_cell(&d.status_text()),
                csv_cell(&d.version),
                csv_cell(&d.date),
                csv_cell(&d.vendor)
            ));
        }
        let path = csv_target_path();
        match std::fs::write(&path, out) {
            Ok(_) => {
                nwg::modal_info_message(
                    &self.window,
                    "CSV / تصدير",
                    &format!("اتحفظ الملف / Saved to:\n{}", path),
                );
            }
            Err(e) => {
                nwg::modal_error_message(
                    &self.window,
                    "CSV / تصدير",
                    &format!("فشل الحفظ / Could not write:\n{}\n{}", path, e),
                );
            }
        }
    }
}

fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn csv_target_path() -> String {
    let name = format!("PCCare-devices-{}.csv", now_hms().replace(':', ""));
    if let Ok(home) = std::env::var("USERPROFILE") {
        let desktop = format!("{}\\Desktop", home);
        if std::path::Path::new(&desktop).is_dir() {
            return format!("{}\\{}", desktop, name);
        }
        return format!("{}\\{}", home, name);
    }
    name
}

/// Version strings sort naturally: 10.0.9 < 10.0.10.
fn version_key(v: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for p in v.split(|c: char| c == '.' || c == '-' || c == ' ') {
        if p.is_empty() {
            continue;
        }
        if p.chars().all(|c| c.is_ascii_digit()) && p.len() < 10 {
            parts.push(format!("{:0>10}", p));
        } else {
            parts.push(p.to_string());
        }
    }
    parts.join(".")
}

/// dd/mm/yyyy -> yyyymmdd so dates sort right.
fn date_key(d: &str) -> String {
    let parts: Vec<&str> = d.split('/').collect();
    if parts.len() == 3 {
        format!("{}{}{}", parts[2], parts[1], parts[0])
    } else {
        d.to_string()
    }
}

/// 16x16 BMP with a filled dot, written to %TEMP% so the ImageList can load it.
fn write_dot_bmp(path: &str, rgb: (u8, u8, u8)) -> bool {
    const S: usize = 16;
    let mut pixels: Vec<u8> = Vec::with_capacity(S * S * 3);
    for y in 0..S {
        for x in 0..S {
            let dx = x as f32 - 7.5;
            let dy = y as f32 - 7.5;
            let inside = dx * dx + dy * dy <= 34.0;
            let (r, g, b) = if inside {
                rgb
            } else {
                (255, 255, 255)
            };
            pixels.push(b);
            pixels.push(g);
            pixels.push(r);
        }
    }
    let data_size = (S * S * 3) as u32;
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(54u32 + data_size).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(S as i32).to_le_bytes());
    out.extend_from_slice(&(S as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    // BMP rows are bottom-up
    for row in (0..S).rev() {
        let start = row * S * 3;
        out.extend_from_slice(&pixels[start..start + S * 3]);
    }
    std::fs::write(path, out).is_ok()
}

fn status_dot_paths() -> (String, String) {
    let dir = std::env::temp_dir();
    let ok = dir.join("pccare-dot-ok.bmp");
    let bad = dir.join("pccare-dot-bad.bmp");
    (
        ok.to_string_lossy().to_string(),
        bad.to_string_lossy().to_string(),
    )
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
        .size(17)
        .build(&mut font);
    nwg::Font::set_global_default(Some(font));

    let mut window = nwg::Window::default();
    nwg::Window::builder()
        .flags(
            nwg::WindowFlags::MAIN_WINDOW
                | nwg::WindowFlags::VISIBLE
                | nwg::WindowFlags::MINIMIZE_BOX,
        )
        .size((1100, 740))
        .position((80, 60))
        .title("PC Care — فحص الأجهزة / Device health")
        .build(&mut window)?;

    let mut title = nwg::Label::default();
    nwg::Label::builder()
        .parent(&window)
        .text("PC Care — قسم الأجهزة / Devices")
        .size((400, 26))
        .position((12, 14))
        .build(&mut title)?;

    let mut search_label = nwg::Label::default();
    nwg::Label::builder()
        .parent(&window)
        .text("بحث / Search")
        .size((70, 22))
        .position((500, 16))
        .build(&mut search_label)?;

    let mut search = nwg::TextInput::default();
    nwg::TextInput::builder()
        .parent(&window)
        .text("")
        .size((230, 28))
        .position((580, 12))
        .build(&mut search)?;

    let mut csv = nwg::Button::default();
    nwg::Button::builder()
        .parent(&window)
        .text("تصدير CSV / Export")
        .size((140, 32))
        .position((820, 10))
        .build(&mut csv)?;

    let mut refresh = nwg::Button::default();
    nwg::Button::builder()
        .parent(&window)
        .text("تحديث / Refresh")
        .size((150, 32))
        .position((968, 10))
        .build(&mut refresh)?;

    let mut tabs: Vec<nwg::Button> = Vec::new();
    for (_, label) in TABS.iter() {
        let mut b = nwg::Button::default();
        nwg::Button::builder()
            .parent(&window)
            .text(*label)
            .size((170, 34))
            .position((12, 50))
            .build(&mut b)?;
        tabs.push(b);
    }

    let mut only_problems = nwg::CheckBox::default();
    nwg::CheckBox::builder()
        .parent(&window)
        .text("المشاكل فقط / Problems only")
        .size((250, 24))
        .position((830, 56))
        .check_state(nwg::CheckBoxState::Unchecked)
        .build(&mut only_problems)?;

    let mut placeholder = nwg::Label::default();
    nwg::Label::builder()
        .parent(&window)
        .text("")
        .size((900, 28))
        .position((12, 120))
        .build(&mut placeholder)?;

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
        .position((12, 120))
        .build(&mut list)?;

    for (i, (name, width)) in COLUMNS.iter().enumerate() {
        list.insert_column(nwg::InsertListViewColumn {
            index: Some(i as i32),
            fmt: None,
            width: Some(*width),
            text: Some((*name).to_string()),
        });
    }

    // Coloured status dots: a small image list with a green and a red dot.
    let (ok_path, bad_path) = status_dot_paths();
    let _ = write_dot_bmp(&ok_path, (34, 160, 60));
    let _ = write_dot_bmp(&bad_path, (200, 40, 40));
    let mut images = nwg::ImageList::default();
    if nwg::ImageList::builder()
        .size((16, 16))
        .build(&mut images)
        .is_ok()
    {
        let _ = images.add_bitmap_from_filename(&ok_path);
        let _ = images.add_bitmap_from_filename(&bad_path);
        list.set_image_list(Some(&images), nwg::ListViewImageListType::Small);
    }

    // Column titles are labels so they can be clicked to sort.
    let mut headers: Vec<nwg::Label> = Vec::new();
    for (name, _) in COLUMNS.iter() {
        let mut label = nwg::Label::default();
        nwg::Label::builder()
            .parent(&window)
            .text(*name)
            .size((100, 24))
            .position((0, 94))
            .build(&mut label)?;
        headers.push(label);
    }

    let mut status = nwg::Label::default();
    nwg::Label::builder()
        .parent(&window)
        .text("")
        .size((1000, 22))
        .position((12, 660))
        .build(&mut status)?;

    Ok(Rc::new(App {
        window,
        title,
        tabs,
        placeholder,
        search_label,
        search,
        csv,
        refresh,
        only_problems,
        list,
        headers,
        status,
        images: RefCell::new(Some(images)),
        data: RefCell::new(Vec::new()),
        last_scan: RefCell::new(String::new()),
        active: Cell::new(0),
        sort_col: Cell::new(1),
        sort_asc: Cell::new(true),
        query: RefCell::new(String::new()),
    }))
}

/// panic = "abort" kills the process, so show what happened before it goes.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let text = format!(
            "حصل خطأ غير متوقع / Unexpected error:\n{}\n\nالبرنامج هيتقفل. / The program will close.",
            info
        );
        nwg::modal_error_message(
            &nwg::Window::default(),
            "PC Care — خطأ / Error",
            &text,
        );
    }));
}

fn main() {
    nwg::init().expect("failed to init native windows gui");
    install_panic_hook();

    // Start with the "Problems only" filter on: `PCCare.exe --problems-only`
    // or the environment variable PCCARE_PROBLEMS_ONLY=1 (used by the CI harness).
    let start_filtered = std::env::args().any(|a| a == "--problems-only")
        || std::env::var("PCCARE_PROBLEMS_ONLY")
            .map(|v| v == "1")
            .unwrap_or(false);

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

    if start_filtered {
        app.only_problems
            .set_check_state(nwg::CheckBoxState::Checked);
    }

    let weak = Rc::downgrade(&app);
    let handler = move |evt, _evt_data, handle| {
        if let Some(app) = weak.upgrade() {
            match evt {
                nwg::Event::OnButtonClick => {
                    if handle == app.refresh.handle {
                        app.scan();
                    } else if handle == app.csv.handle {
                        app.export_csv();
                    } else if handle == app.only_problems.handle {
                        app.fill();
                    } else {
                        for (i, b) in app.tabs.iter().enumerate() {
                            if handle == b.handle {
                                app.set_tab(i);
                                break;
                            }
                        }
                    }
                }
                nwg::Event::OnLabelClick => {
                    for (i, label) in app.headers.iter().enumerate() {
                        if handle == label.handle {
                            app.sort_by(i);
                            break;
                        }
                    }
                }
                nwg::Event::OnTextInput => {
                    if handle == app.search.handle {
                        *app.query.borrow_mut() = app.search.text();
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
    app.set_tab(0);
    nwg::dispatch_thread_events();
}
