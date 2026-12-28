# Keyra · Quy tắc giao diện

Keyra ưu tiên bàn phím. Khi bảng tìm kiếm mở, người dùng có thể gõ ngay, nhìn thấy dòng đang chọn và biết phím Enter sẽ làm gì. Các thao tác quản lý tệp nằm ở một màn riêng.

## Launcher Compact — Win + Space

![Launcher ở 125% DPI, đang chọn kết quả đầu tiên](docs/keyra-windows.png)

Ảnh chụp ở 125%: 650 × 340 px. Các kích thước dưới đây tính ở 96 DPI.

| Vùng | Kích thước và hành vi |
| --- | --- |
| Khung | 520 × 272, bán kính 17. Căn giữa vùng làm việc theo kích thước đầy đủ. Khi lọc, chỉ cạnh dưới thay đổi để ô nhập đứng yên. |
| Tìm kiếm | Cao 58. Kính lúp, ô nhập có focus và biểu tượng thư mục **Quản lý tệp**. Trong màn tệp, mũi tên trái quay lại. |
| Kết quả | Tối đa 4 dòng, bước 40, bắt đầu ở y = 68. Dòng chọn cao 38, xanh nhạt, chữ SemiBold. Icon nằm trong ô 24 × 24. Chấm xanh lá báo đang mở. Tệp có thư mục cha ở dòng phụ. |
| Chân bảng | Cao 44. Bên trái hướng dẫn di chuyển hoặc thông báo trạng thái, bên phải ghi hành động của Enter. |

- ↑ / ↓ di chuyển, quay vòng ở hai đầu. Esc đóng bảng. Tab và Shift + Tab đi qua các nút đang hiện. Viền xanh đánh dấu nút có focus.
- Enter ở ô nhập: **Mở**, **Chuyển tới** nếu đã nhận diện cửa sổ, hoặc **Thử mở lại** nếu mất đường dẫn. Không dùng màu làm dấu hiệu duy nhất.
- **Mở mới · Ctrl + Enter** nằm giữa chân bảng khi có kết quả và ô nhập đang được chọn. Dùng cho cả ứng dụng và tệp, bỏ qua bước tìm cửa sổ cũ. Khi chuyển sang nút quản lý bằng Tab, ẩn hướng dẫn này và không kích hoạt nút bằng Ctrl + Enter.
- Tab → Enter từ ô nhập mở **Quản lý tệp**. Chỉ màn này có **+ Thêm tệp** và **Gỡ**. Gỡ xóa đường dẫn và điểm sử dụng khỏi Keyra, giữ tệp trên đĩa. **←** trở lại tìm kiếm.
- Không có kết quả: gợi ý đổi từ khóa. Chưa có tệp: hướng dẫn thêm tệp. Nếu cập nhật ứng dụng lỗi, giữ danh sách cũ.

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

Sau 600 ms giữ riêng Caps, hiện bảng 448 × 122 ở 96 DPI gần cạnh dưới vùng làm việc, không chiếm focus. Góc phải ghi Caps + H để bật/tắt Hyper. Hai cột hiển thị F để chọn theo nhãn và ↑ ↓ để cuộn. Dòng cuối hướng dẫn vuốt trên chữ để bôi đen. Thả Caps hoặc bắt đầu thao tác để ẩn.

## Nhãn và thông báo

| Trạng thái | Hình thức | Hành động |
| --- | --- | --- |
| Nhãn thường | Vàng nhạt, chữ đậm tối | Chọn phần tử hoặc vùng chữ |
| Vùng cuộn | Tím, chữ trắng, ↕ | Ghim vùng |
| Đã ghim | Xanh bạc hà, chữ tối, ✓ | Bỏ ghim |
| Đang quét hoặc không có nhãn | Nền trắng, viền mảnh, gần cạnh dưới | Esc hủy |

Nhãn cao 22 pixel vật lý, rộng 30 hoặc 46 để khớp thuật toán tránh chồng nhãn. Khi gõ, chỉ hiển thị phần mã còn lại của các nhãn khớp.

## Màu và chữ

Nguồn dùng chung: [ui.rs](crates/keyra-windows/src/ui.rs). Bảng ghi RGB; Win32 dùng COLORREF theo thứ tự BGR. Nhúng [Inter 4.1](https://github.com/rsms/inter/releases/tag/v4.1) theo [SIL OFL](crates/keyra-windows/assets/inter/LICENSE.txt), chỉ nạp trong tiến trình Keyra. Ô nhập 20, tên kết quả 14 Regular, dòng chọn 14 SemiBold, thông tin phụ 12. Nhãn dùng 14 px bold. Kính lúp và thư mục dùng Segoe MDL2 Assets.

Icon 22 px ở 96 DPI, căn giữa ô 24 px. Ưu tiên logo trong suốt dành cho nền sáng của ứng dụng, sau đó dùng icon Shell. Luồng nền dùng Windows Imaging Component để thu nhỏ ảnh có kênh alpha, không phóng ảnh nhỏ. Ở 125%, icon 28 px nằm trong ô 30 px. Lưu sẵn hai bản theo màu nền trắng và xanh nhạt ở từng kích thước để khi đổi dòng chỉ cần vẽ ảnh ở đúng kích thước.

| Vai trò | RGB |
| --- | --- |
| Nền / đường phân cách | `#FFFFFF` / `#E5E6EE` |
| Chữ chính / phụ | `#20212B` / `#5C6070` |
| Nền dòng chọn / điểm nhấn | `#EDF4FF` / `#1962C4` |
| Nền phím Caps / viền | `#F5F6FA` / `#C8CBD8` |
| Đang mở / nền nhãn đã ghim | `#26986B` / `#95E6C9` |
| Mất đường dẫn, lỗi / nền nút Gỡ | `#B42336` / `#FFF0F1` |
| Nhãn thường / vùng cuộn | `#FFE686` / `#7743E8` |

## Triển khai và kiểm tra

Giao diện dùng Rust, Win32 và GDI. Không truy vấn Shell, UI Automation hoặc ổ đĩa trong WM_PAINT. Tải icon cho các dòng đang hiện trên luồng nền, dùng mã ứng dụng hoặc phần mở rộng làm khóa. Khi vượt 128 mục, giữ lại nhóm đang hiện. Hiển thị chữ cái dự phòng nếu Shell chưa trả icon. Trạng thái cập nhật khoảng 2 giây một lần khi mở bảng.

Khi đổi bố cục, kiểm tra ở 100%, 125%, 150%: không cắt dấu tiếng Việt, vị trí click khớp dòng, Tab bỏ qua nút ẩn, Enter khớp dòng hướng dẫn. Kiểm tra tìm kiếm rỗng, tên dài, mất đường dẫn, thêm/gỡ và chuyển cửa sổ. Chạy benchmark giao diện trên desktop tương tác:

```powershell
cargo test --release --locked -p keyra-windows bench_launcher_ui -- --ignored --nocapture
```

## Ubuntu · GTK4

`crates/keyra-linux/src/launcher.rs` tạo cửa sổ 620 × 452 mặc định; `launcher.css` định nghĩa màu và khoảng cách. Dùng phông hệ thống, nền #f5f6fa, hàng chọn #dbe9ff và chữ #1349a8. Giữ tiêu điểm trong ô tìm kiếm khi dùng phím mũi tên. Nút thêm tệp chỉ xuất hiện trong chế độ quản lý. Thử tên dài, có dấu và tỷ lệ hiển thị lớn trước khi đổi kích thước.
