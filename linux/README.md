# Keyra · Ubuntu 24.04 LTS · GNOME 46 Wayland

Bản thử nghiệm 8 có năm thao tác:

| Phím | Chức năng |
| --- | --- |
| Super (Win) + Space | Tìm ứng dụng và tệp. |
| Caps + F | Gõ nhãn vàng để nhấp trái. Nhãn tím ghim hoặc bỏ ghim vùng cuộn. |
| Giữ Caps + vuốt một ngón | Bôi đen chữ. |
| Caps + ↑/↓ | Cuộn trang, giữ để tăng tốc. |
| Caps + H | Bật hoặc tắt Hyper. |

## Cập nhật

Chạy `keyra disable` trước khi cài gói mới, sau đó làm theo các bước bên dưới. Đăng xuất để GNOME nạp lại mã tiện ích.

Nếu đã cài cùng phiên bản, thay lệnh cài đặt bên dưới bằng `sudo apt install --reinstall ./keyra-ubuntu24.04_amd64.deb`.

## Cài lần đầu

Dùng Ubuntu Desktop 24.04 amd64, GNOME Shell 46, phiên Wayland. Mở Terminal tại thư mục chứa gói:

```sh
sudo apt install ./keyra-ubuntu24.04_amd64.deb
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
- Keyra dùng AT-SPI để nhận diện chữ, gồm terminal. Với liên kết, chỉ chọn trong cùng vùng chữ nếu ứng dụng hỗ trợ đặt vùng chọn. Bỏ qua nút và ô mật khẩu. Khi vuốt nhanh, Keyra chờ kết quả tối đa 150 ms sau khi thả Caps, hủy nếu đổi cửa sổ hoặc di chuyển tiếp. Nếu con trỏ đứng im khi giữ phím, kiểm tra chế độ tắt touchpad khi gõ. Chạm hai ngón để nhấp phải do hệ điều hành xử lý.
- Caps + F nhận sớm mã nhãn trong 500 ms đầu. Backspace nhập lại, Esc đóng. Nếu không có nhãn trong Chrome, kiểm tra `chrome://accessibility`.
- Trong launcher dùng ↑/↓, Enter để mở hoặc chuyển cửa sổ, Ctrl + Enter để yêu cầu mở mới. Quản lý tệp → + Thêm tệp; Gỡ chỉ xóa khỏi danh sách. Tệp, điểm sử dụng và bí danh nằm tại `~/.config/keyra/`. Có thể thêm dòng `gc=Google Chrome` vào `aliases.txt`.

## Đổi phím tắt

Mở menu **K** trên thanh trên cùng rồi chọn **Phím tắt**, hoặc bấm nút **Phím tắt** trong cửa sổ tìm kiếm. Dùng ↑/↓ chọn dòng, nhấn Enter rồi nhấn phím mới. Esc hủy, Backspace trả dòng đó về mặc định, nút **Mặc định** trả tất cả.

- **Mở tìm kiếm** cần một phím kèm Ctrl, Alt hoặc Super. Khi không dùng Super + Space nữa, Keyra trả tổ hợp này lại cho bộ chuyển nguồn nhập của GNOME.
- Bốn phím sau Caps là một phím đơn, không trùng nhau: chữ, số, mũi tên, Space hoặc F1–F12.
- Phím được lưu trong GSettings của tiện ích và có hiệu lực ngay. Menu K và bảng hướng dẫn hiển thị theo phím đang dùng.

## Nếu Caps không hoạt động

Chạy `keyra info`. Lệnh in các tùy chọn bàn phím, nguồn nhập và phím đang dùng, không in nội dung bạn gõ. Nếu có dòng **Xung đột Caps Lock**, một tùy chọn khác (ví dụ từ GNOME Tweaks) đang đổi chức năng Caps. Chạy `keyra caps-clear` để gỡ các tùy chọn đó và bật Caps cho Keyra, hoặc tự gỡ rồi chạy `keyra caps-on`.

## Khác biệt với Windows

- Ô tìm kiếm tìm theo cả chữ đang soạn của bộ gõ (ibus-unikey, ibus-bamboo), không cần nhấn Space để kết thúc từ. GNOME Shell canh giữa và đưa cửa sổ tìm kiếm lên trước.
- Wayland dùng vùng chữ do ứng dụng cung cấp thay cho kiểu con trỏ chữ I. Vuốt rất nhanh hoặc ứng dụng tự vẽ chữ có thể không được nhận diện.
- Cuộn ưu tiên vùng đã ghim, vùng chứa tiêu điểm rồi vùng lớn nhất. Nếu chưa có kết quả sau 100 ms hoặc thả phím sớm, dùng giữa cửa sổ. Con trỏ có thể di chuyển tạm thời.
- Nhãn được quét trước sau 160 ms giữ yên. Keyra có thể dùng lại kết quả trong 1,2 giây trên cùng cửa sổ sau kiểm tra mẫu, kiểm tra luân phiên tối đa 8 mục mỗi 350 ms và xác minh mục trước khi bấm. Khi quét lại, giữ lớp nhãn và mã của các mục còn nhận diện được nếu bộ mã cho phép. Nếu nhóm mục ứng với ký tự đang gõ thay đổi, nhập lại mã để tránh chọn nhầm. Không phát hiện được mọi thay đổi trong ứng dụng.
- Enter ưu tiên cửa sổ đang mở. Nếu chưa tìm thấy, thử tab nền có đường dẫn đầy đủ duy nhất qua AT-SPI. Ctrl + Enter yêu cầu cửa sổ mới nếu ứng dụng hỗ trợ. Khi không hỗ trợ, Keyra mở theo mặc định của hệ thống. Danh sách hiển thị theo nhóm 40 mục. Sau khi đóng bằng Esc hoặc chọn kết quả, GTK chờ khoảng 15 giây để mở lại nhanh. Worker AT-SPI nghỉ khoảng 8 giây rồi thoát.

## Rust Core

Gói cài một chương trình Rust `/usr/bin/keyra`. Giao diện GTK4 (gtk-rs) gọi trực tiếp `keyra-core`. GNOME Shell dùng GJS để nhận phím, vẽ nhãn và chuyển cửa sổ. Tiện ích trao đổi JSON theo dòng với `keyra launcher --shell` và `keyra --scan` (AT-SPI). Không cần Python. Cả hai hệ điều hành dùng chung thuật toán Rust, bí danh mặc định và lịch sử có chu kỳ giảm điểm 7 ngày. Lịch sử Preview 3 được nhập từ `usage.json` nếu chưa có `usage.tsv`. Bản JSON cũ được giữ nguyên. Khi đóng gói, Rust sinh `core.js` cho GNOME từ bảng nhãn, ngưỡng kéo và tốc độ cuộn chung.

## Khôi phục và kiểm thử

**Ctrl + Alt + Esc** hoặc menu K → Khôi phục Caps Lock gỡ ánh xạ Caps. Dùng `keyra caps-on` để bật lại. Nếu tổ hợp bị ứng dụng khác giữ, chạy `keyra caps-off`.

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
