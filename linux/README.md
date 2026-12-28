# Keyra · Ubuntu 24.04 LTS · GNOME 46 Wayland

Bản thử nghiệm 6 có năm thao tác:

| Phím | Chức năng |
| --- | --- |
| Super (Win) + Space | Tìm ứng dụng và tệp. |
| Caps + F | Gõ nhãn vàng để nhấp trái. Nhãn tím ghim hoặc bỏ ghim vùng cuộn. |
| Giữ Caps + vuốt một ngón | Bôi đen chữ. |
| Caps + ↑/↓ | Cuộn trang, giữ để tăng tốc. |
| Caps + H | Bật hoặc tắt Hyper. |

## Cài hoặc cập nhật

Với Preview 1–5, chạy `keyra disable` trước khi cài. Nếu đã đổi Caps thành Super bằng Preview 1, chạy thêm `keyra caps-off` bằng bản cũ trước khi nâng cấp nếu muốn bỏ ánh xạ đó. Trong thư mục chứa gói:

```sh
sudo apt install ./keyra-ubuntu24.04-preview6_amd64.deb
keyra prepare
```

Đăng xuất rồi đăng nhập lại vào GNOME. Chạy bằng tài khoản thường:

```sh
keyra enable
keyra caps-on
keyra info
```

`keyra enable` chuyển Super + Space từ bộ gõ GNOME sang Keyra. `keyra default-space` trả lại cho bộ gõ, `keyra win-space` gán lại cho Keyra. Nếu bật tiện ích thất bại, Keyra khôi phục cấu hình phím trước đó. Menu K vẫn có thể mở tìm kiếm. `keyra prepare` tạo quy tắc XKB trong `~/.config/xkb/`, chỉ thay bản đồ phím Preview 2 chưa tùy chỉnh. Không dùng quyền root cho các lệnh Keyra.

## Cách dùng

- Đặt con trỏ trên chữ trong cửa sổ hiện tại, giữ Caps, di một ngón trên touchpad hoặc di chuột ít nhất 5 pixel. Không cần nhấn touchpad. Thả Caps để kết thúc bôi đen. Nhấn Ctrl + C nếu muốn sao chép. Nếu chỉ giữ Caps khoảng 600 ms, Keyra hiện hướng dẫn. Tắt Hyper bằng Caps + H thì chạm Caps để chuyển gõ hoa; vẫn dùng Caps + H để bật lại.
- Keyra xác nhận vùng chữ qua AT-SPI, không đọc nội dung để dò chữ. Bỏ qua ô mật khẩu, nút và vùng terminal được nhận diện. Ứng dụng cần hỗ trợ bôi đen. Nếu chưa thấy bôi đen, giữ Caps thêm một chút trước khi vuốt. Nếu không di chuyển được con trỏ khi giữ phím, kiểm tra tùy chọn tắt touchpad khi gõ.
- Với Caps + F, thả hai phím, đợi nhãn rồi gõ. Backspace nhập lại, Esc đóng. Một số ứng dụng thiếu thông tin AT-SPI; có thể kiểm tra Chrome tại `chrome://accessibility`.
- Trong launcher dùng ↑/↓, Enter để mở hoặc chuyển cửa sổ, Ctrl + Enter để yêu cầu mở mới. Quản lý tệp → + Thêm tệp; Gỡ chỉ xóa khỏi danh sách. Tệp, điểm sử dụng và bí danh nằm tại `~/.config/keyra/`. Có thể thêm dòng `gc=Google Chrome` vào `aliases.txt`.

## Khác biệt với Windows

- Wayland dùng vùng chữ do ứng dụng cung cấp thay cho kiểu con trỏ chữ I. Vuốt rất nhanh hoặc ứng dụng tự vẽ chữ có thể không được nhận diện.
- Cuộn có thể làm con trỏ di chuyển tạm thời. Vùng cuộn được phát hiện lúc quét nhãn. Khi giữ Caps đứng yên, Keyra có thể quét trước sau 160 ms. Chỉ dùng kết quả trong cùng lần giữ, tối đa 750 ms, và xác minh lại trước khi nhấp. Tiến trình AT-SPI nghỉ khoảng 8 giây rồi thoát.
- Việc chuyển về tệp đang mở dựa vào tiêu đề cửa sổ, không dò tab nền. Cấu hình GNOME thay cho TOML và cơ chế khởi động Windows.

## Rust Core

Gói cài một chương trình Rust `/usr/bin/keyra`. Giao diện GTK4 (gtk-rs) gọi trực tiếp `keyra-core`. GNOME Shell dùng GJS để nhận phím, vẽ nhãn và chuyển cửa sổ. Tiện ích trao đổi JSON theo dòng với `keyra launcher --shell` và `keyra --scan` (AT-SPI). Không cần Python. Cả hai hệ điều hành dùng chung thuật toán Rust, bí danh mặc định và lịch sử có chu kỳ giảm điểm 7 ngày. Lịch sử Preview 3 được nhập từ `usage.json` nếu chưa có `usage.tsv`. Bản JSON cũ được giữ nguyên. Khi đóng gói, Rust sinh `core.js` cho GNOME từ bảng nhãn, ngưỡng kéo và tốc độ cuộn chung.

## Khôi phục và kiểm thử

`keyra disable` tắt tiện ích, trả lại Super + Space và gỡ lớp phím đang dùng. `keyra caps-off` gỡ riêng ánh xạ Caps. Để gỡ gói chạy `sudo apt remove keyra` sau khi tắt.

Dùng Rust stable, Node.js 22+ và các thư viện sau trên Ubuntu amd64. Chạy từ thư mục gốc:

```sh
sudo apt install build-essential pkg-config libclang-dev libgtk-4-dev libatspi2.0-dev libxkbcommon-dev libglib2.0-bin gsettings-desktop-schemas at-spi2-core xvfb xauth dbus-daemon
sh linux/build-deb.sh
GSETTINGS_BACKEND=memory GTK_A11Y=atspi GDK_BACKEND=x11 GSK_RENDERER=cairo LIBGL_ALWAYS_SOFTWARE=1 \
  dbus-run-session -- xvfb-run -a -s "-screen 0 1024x768x24 -extension GLX" \
  cargo test --locked -p keyra-linux -- --include-ignored
node linux/test_drag.mjs
```

Kiểm tra thêm trên GNOME 46 với touchpad thật, đặc biệt là đổi bộ gõ, bật lại Hyper và thao tác khi màn hình bị khóa.

Trong mã nguồn, `crates/keyra-linux/src/launcher.rs` dựng giao diện, `launcher/actions.rs` xử lý phím và mở mục, `launcher/tests.rs` kiểm tra quản lý tệp và chuyển cửa sổ. Xem `docs/benchmark-linux.md` trong repo để đo độ trễ trên Wayland.
