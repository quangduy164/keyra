# Keyra · Quy tắc giao diện

Keyra ưu tiên bàn phím. Khi bảng tìm kiếm mở, người dùng có thể gõ ngay, nhìn thấy dòng đang chọn và biết phím Enter sẽ làm gì. Các thao tác quản lý tệp nằm ở một màn riêng.

Ưu tiên phản hồi phím và độ mượt khi mở, lọc và chuyển màn. Khi tối ưu RAM, so sánh cả trung vị và P95 trên cùng dữ liệu; nếu P95 tăng, giữ bản ổn định cho đến khi xác minh được nguyên nhân.

## Launcher Windows · tìm kiếm và quản lý tệp

![Tìm kiếm ở 125%](docs/keyra-windows.png)

![Quản lý tệp ở 125%](docs/keyra-files.png)

Ảnh dựng từ cửa sổ thử với dữ liệu mẫu ở 125% (650 × 367 px). Ảnh không bao gồm bóng hay hiệu ứng của trình quản lý cửa sổ. Kích thước bên dưới tính theo DIP (96 DPI). Dùng cùng một khung khi đổi chế độ để vị trí nhập không nhảy.

| Vùng | Kích thước và hành vi |
| --- | --- |
| Khung | 520 × 294 khi đủ 4 dòng, bo 8. Căn giữa vùng làm việc theo kích thước đầy đủ. Khi lọc chỉ đổi cạnh dưới. Yêu cầu DWM bo góc; Windows cũ dùng vùng cắt thay thế. |
| Đầu bảng | Cao 58. Tìm kiếm: kính lúp trái, quản lý tệp phải. Quản lý: quay lại trái, **+ Thêm tệp** phải. Ô nhập bắt đầu ở x = 55, giữ tiêu điểm khi chuyển chế độ. |
| Danh sách | Tối đa 4 dòng, bắt đầu ở y = 68, bước 46. Nền dòng cao 42, bo 9, lề ngang 10. Tâm icon x = 34, chữ từ x = 56. Dòng đang chọn xanh nhạt, tên SemiBold; hover chỉ đổi nền nếu chưa chọn. |
| Tệp | Dòng phụ ghi thư mục cha. Khi trùng tên và thư mục, hoặc khi rê chuột, hiện đường dẫn thư mục, rút gọn bằng dấu … nếu thiếu chỗ. Chấm xanh báo đang mở, chữ đỏ báo mất đường dẫn. |
| Chân bảng | Cao 42. Trái: di chuyển hoặc số tệp khớp. Phải: hành động và phím Enter. Phím nền xám cao 22, bo 5, không viền. Lỗi được ưu tiên toàn chiều rộng. |

- ↑ / ↓ di chuyển, quay vòng. Esc đóng. Tab / Shift + Tab đi qua các nút đang hiện. Viền xanh đánh dấu nút có tiêu điểm bàn phím.
- Enter trong ô nhập: **Mở**, **Chuyển tới** hoặc **Thử mở lại**. Ctrl + Enter yêu cầu mở mới. Hai hành động được mô tả bằng chữ, không chỉ dùng màu. Khi nút có tiêu điểm, Enter kích hoạt nút, Ctrl + Enter không kích hoạt.
- Tab → Enter từ ô tìm kiếm mở Quản lý tệp. Nút × chỉ hiện trên dòng chọn, dòng dưới chuột hoặc khi nút có tiêu điểm. Vùng bấm 30 × 30, chỉ đỏ khi trỏ vào hoặc nhấn. Nút Gỡ xóa đường dẫn và điểm sử dụng trong Keyra, giữ tệp trên đĩa. Luôn tô nền ngoài góc bo theo **màu thực của dòng**.
- Chưa có tệp: gợi ý **+ Thêm tệp**. Không khớp: gợi ý đổi từ khóa. Nếu cập nhật ứng dụng lỗi, giữ danh sách cũ.

## Màn Phím tắt

![Phím tắt ở 125%](docs/keyra-keys.png)

Dùng chung khung và đầu bảng với Quản lý tệp: quay lại bên trái, tiêu đề 14 SemiBold tại x = 56, nút **Mặc định** bên phải. Năm dòng cố định, bước 46, cao tổng 340. Tên chức năng bên trái từ x = 24, phím đang dùng trong ô xám bo 6 căn phải tại x = 496; ô của dòng chọn màu trắng.

- Enter hoặc nhấp vào dòng chuyển ô phím thành **Nhấn phím mới…** màu điểm nhấn. Ô nhập ẩn (rộng 0) giữ tiêu điểm để ↑/↓, Tab và Esc hoạt động như các màn khác.
- Lỗi (trùng phím, thiếu phím bổ trợ, phím chưa hỗ trợ, phím bị chiếm) hiện màu đỏ ở chân bảng và dòng vẫn chờ phím khác. Không dùng hộp thoại.
- Chân bảng: trái ghi ↑ ↓ Chọn và Backspace Mặc định, phải ghi **Đổi phím · Enter**. Khi đang ghi phím: Esc Hủy.
- Khi thêm chức năng đổi phím được, thêm một `Slot` trong `keyra-core/src/keys.rs`; số dòng và chiều cao tự theo `Slot::ALL`.

## Logo Keyra

![Logo Keyra khi bật và tắt Hyper](docs/keyra-logo.png)

Chữ K trắng có nhánh dưới gấp màu sáng. Nền xanh khi Hyper bật, xám khi tắt. Tệp thực thi dùng bản xanh. Cả hai bộ icon có 11 kích thước từ 16 đến 256 px, gồm 20 px cho mức thu phóng 125%.

Sửa [bản gốc SVG](crates/keyra-app/assets/keyra.svg), chạy `python scripts/icons.py` với Pillow và resvg-py rồi build lại. Bản build thông thường dùng hai tệp ICO có sẵn.

## Menu khay hệ thống

![Menu Keyra khi bật Hyper](docs/keyra-tray.png)

Menu mở cạnh biểu tượng K, dùng Inter 14 cho nhãn và Inter 12 cho trạng thái và phím tắt. Mỗi dòng cao 38 ở 96 DPI. Dòng chọn có nền xanh nhạt, riêng lệnh thoát có chữ đỏ và đường phân cách. Trạng thái Hyper có cả chữ và chấm màu. Khi Hyper tắt, Hint Mode chuyển sang màu xám và không nhận phím chọn.

Trong menu, dùng H để bật/tắt Hyper, F để chọn theo nhãn và Q để thoát. Các tổ hợp Caps hiển thị bên phải cũng có thể dùng từ ứng dụng khác.

## Hướng dẫn giữ Caps

![Bảng hướng dẫn Caps mặc định](docs/keyra-panel.png)

Sau 600 ms giữ riêng Caps, hiện bảng 448 × 122 ở 96 DPI gần cạnh dưới vùng làm việc, không chiếm focus. Góc phải ghi Caps + H để bật/tắt Hyper. Hai cột hiển thị F để chọn theo nhãn và ↑ ↓ để cuộn. Dòng cuối hướng dẫn vuốt để bôi đen hoặc kéo như giữ chuột trái. Thả Caps hoặc bắt đầu thao tác để ẩn.

## Nhãn và thông báo

| Trạng thái | Hình thức | Hành động |
| --- | --- | --- |
| Nhãn thường | Vàng nhạt, chữ đậm tối | Chọn phần tử hoặc vùng chữ |
| Vùng cuộn | Tím, chữ trắng, ↕ | Ghim vùng |
| Đã ghim | Xanh bạc hà, chữ tối, ✓ | Bỏ ghim |
| Đang quét hoặc không có nhãn | Nền trắng, viền mảnh, gần cạnh dưới | Esc hủy |

Nhãn cao 22 pixel vật lý, rộng 30 hoặc 46 để khớp thuật toán tránh chồng nhãn. Khi gõ, chỉ hiển thị phần mã còn lại của các nhãn khớp.

## Màu và chữ

### Launcher Windows

Màu trong [render.rs](crates/keyra-windows/src/launcher/render.rs) dùng **RGB**. Không truyền trực tiếp hằng COLORREF của GDI vào Direct2D.

| Vai trò | RGB |
| --- | --- |
| Nền / phân cách / viền khung | `#FFFFFF` / `#EAEAEC` / `#DCDFE5` |
| Chữ chính / phụ | `#18181B` / `#686873` |
| Dòng chọn / hover | `#F0F5FF` / `#F6F7F9` |
| Điểm nhấn / nền phím | `#2563EB` / `#F3F4F6` |
| Đang mở / lỗi / nền Gỡ khi trỏ vào | `#16A375` / `#CB343E` / `#FFE7E9` |

Nhúng [Inter 4.1](crates/keyra-windows/assets/inter/LICENSE.txt) theo SIL OFL. DirectWrite dùng bộ phông riêng trong bộ nhớ, dự phòng Segoe UI. Tên 14 Regular, dòng chọn 14 SemiBold, thao tác 13 SemiBold, thông tin phụ 12. Ô nhập Win32 EDIT dùng Inter 17; chỉ tự vẽ gợi ý lúc trống, nhường việc nhập và IME cho Windows.

Icon ứng dụng 22 DIP, căn giữa và làm tròn theo pixel vật lý (28 px ở 125%). Ưu tiên logo trong suốt cho nền sáng rồi icon Shell. WIC thu nhỏ ở luồng nền, không phóng icon nhỏ. Lưu một bản BGRA có alpha nhân trước; Direct2D trộn lên nền dòng. TXT, kính lúp, thư mục, mũi tên, dấu cộng và × dùng nét vector. Khay, hướng dẫn Caps và nhãn vẫn dùng GDI với bảng COLORREF riêng trong [ui.rs](crates/keyra-windows/src/ui.rs).

## Mở rộng và kiểm tra

1. Thêm dữ liệu và điều kiện hiển thị vào [model.rs](crates/keyra-windows/src/launcher/model.rs) và [launcher.rs](crates/keyra-windows/src/launcher.rs). Dùng chung WIDTH, LIST_Y, ROW_H, FOOTER_H để vẽ và xác định vùng bấm. Cập nhật tổng chiều cao và vị trí nút khi thay đổi bố cục.
2. Đặt hình cơ bản, font và vòng đời tài nguyên trong [canvas.rs](crates/keyra-windows/src/launcher/canvas.rs). Chỉ dùng Direct2D trên luồng giao diện. Tái sử dụng đích vẽ, cọ và kiểu chữ; giải phóng sau 15 giây đóng bảng. Không gọi Shell, UI Automation hay đọc đĩa trong WM_PAINT.
3. Đặt màu, biểu tượng và trạng thái trong render.rs. Với nút mới, thêm tên truy cập, trạng thái thường / hover / nhấn / focus, thứ tự Tab và mô tả Enter. Nút ẩn không nhận Tab. Xử lý phím và chuột trong [input.rs](crates/keyra-windows/src/launcher/input.rs), hành động trong [actions.rs](crates/keyra-windows/src/launcher/actions.rs).
4. Giữ lớp cửa sổ riêng `Keyra.Launcher.Window`. Không dùng `STATIC` cho cửa sổ cha: khi hộp chọn tệp bật lại cửa sổ, Windows có thể tự vẽ tiêu đề đè lên danh sách. Kiểm tra cả khi hủy chọn tệp bằng `cargo test --locked -p keyra-windows launcher_keeps_rows_after_modal -- --ignored` trên desktop trống; ảnh WM_PRINT không phát hiện lỗi này.
5. Thử ở 100%, 125%, 150% với tên tiếng Việt, IME, tên dài, trùng tên, danh sách trống, tệp mất và thay đổi lựa chọn. Kiểm tra nền dưới icon, góc nút × và đường đi của Tab. Không dùng đường dẫn cá nhân trong ảnh mẫu.

Chạy từ thư mục gốc trong PowerShell. Bài đầu xuất hai màn mẫu dạng BGRA theo thứ tự dòng từ trên xuống, rộng 520/650/780, cao `floor(294 × width / 520)`. Đổi sang PNG trước khi cập nhật ảnh tài liệu. Bài thứ hai cần PowerShell ở tiền cảnh; bỏ lượt không lấy được focus.

```powershell
$env:KEYRA_PREVIEW_DIR = (Resolve-Path target).Path
cargo test --locked -p keyra-windows file_list_preview -- --ignored
cargo test --release --locked -p keyra-windows bench_launcher_ui -- --ignored --nocapture
```

## Ubuntu · GTK4

Màn Phím tắt dùng lại danh sách: năm dòng tên chức năng và ô phím bên phải, tiêu đề thay ô nhập, nút **← Quay lại** và **Mặc định**. Lỗi hiện ở dòng trạng thái. Tiện ích GNOME canh giữa cửa sổ theo vùng làm việc của màn hình hiện tại.

`crates/keyra-linux/src/launcher.rs` tạo cửa sổ 620 × 452 mặc định; `launcher.css` định nghĩa màu và khoảng cách. Dùng phông hệ thống, nền #f5f6fa, hàng chọn #dbe9ff và chữ #1349a8. Giữ tiêu điểm trong ô tìm kiếm khi dùng phím mũi tên. Nút thêm tệp chỉ xuất hiện trong chế độ quản lý. Thử tên dài, có dấu và tỷ lệ hiển thị lớn trước khi đổi kích thước.
