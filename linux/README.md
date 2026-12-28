# Keyra · Ubuntu 24.04 LTS · GNOME 46 Wayland

Bản thử nghiệm 4 có năm thao tác:

| Phím | Chức năng |
| --- | --- |
| Super (Win) + Space | Tìm ứng dụng và tệp. |
| Caps + F | Gõ nhãn vàng để nhấp trái. Nhãn tím ghim hoặc bỏ ghim vùng cuộn. |
| Giữ Caps + vuốt một ngón | Kéo chọn chữ, thả Caps để gửi Ctrl + C. |
| Caps + ↑/↓ | Cuộn trang, giữ để tăng tốc. |
| Caps + H | Bật hoặc tắt Hyper. |

## Cài hoặc cập nhật

Với Preview 1–3, chạy `keyra disable` trước khi cài. Nếu đã đổi Caps thành Super bằng Preview 1, chạy thêm `keyra caps-off` bằng bản cũ trước khi nâng cấp nếu muốn bỏ ánh xạ đó. Trong thư mục chứa gói:

```sh
sudo apt install ./keyra-ubuntu24.04-preview4_amd64.deb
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

- Đặt con trỏ trên chữ trong cửa sổ hiện tại, giữ Caps, di một ngón trên touchpad hoặc di chuột ít nhất 5 pixel. Không cần nhấn touchpad. Thả Caps để sao chép. Esc hủy trước khi thả. Nếu chỉ giữ Caps khoảng 600 ms, Keyra hiện hướng dẫn. Tắt Hyper bằng Caps + H thì chạm Caps để chuyển gõ hoa; vẫn dùng Caps + H để bật lại.
- Keyra xác nhận vùng chữ qua AT-SPI, không đọc nội dung để dò chữ. Bỏ qua ô mật khẩu, nút và vùng terminal được nhận diện. Ứng dụng cần hỗ trợ bôi đen và Ctrl + C. Nếu chưa thấy bôi đen, giữ Caps thêm một chút trước khi vuốt. Nếu không di chuyển được con trỏ khi giữ phím, kiểm tra tùy chọn tắt touchpad khi gõ.
- Với Caps + F, thả hai phím, đợi nhãn rồi gõ. Backspace nhập lại, Esc đóng. Một số ứng dụng thiếu thông tin AT-SPI; có thể kiểm tra Chrome tại `chrome://accessibility`.
- Trong launcher dùng ↑/↓, Enter để mở hoặc chuyển cửa sổ, Ctrl + Enter để yêu cầu mở mới. Quản lý tệp → + Thêm tệp; Gỡ chỉ xóa khỏi danh sách. Tệp, điểm sử dụng và bí danh nằm tại `~/.config/keyra/`. Có thể thêm dòng `gc=Google Chrome` vào `aliases.txt`.

## Khác biệt với Windows

- Wayland dùng vùng chữ do ứng dụng cung cấp thay cho kiểu con trỏ chữ I. Vuốt rất nhanh hoặc ứng dụng tự vẽ chữ có thể không được nhận diện.
- Cuộn có thể làm con trỏ di chuyển tạm thời. Vùng cuộn được phát hiện lúc quét nhãn. Khi giữ Caps đứng yên, Keyra có thể quét trước sau 160 ms. Chỉ dùng kết quả trong cùng lần giữ, tối đa 750 ms, và xác minh lại trước khi nhấp. Tiến trình AT-SPI nghỉ khoảng 8 giây rồi thoát.
- Việc chuyển về tệp đang mở dựa vào tiêu đề cửa sổ, không dò tab nền. Cấu hình GNOME thay cho TOML và cơ chế khởi động Windows.

## Rust Core

GTK gửi danh sách ứng dụng, tệp và truy vấn cho chương trình `keyra-linux` qua đường ống riêng. Cả hai hệ điều hành dùng chung thuật toán Rust, bí danh mặc định và lịch sử có chu kỳ giảm điểm 7 ngày. Lịch sử Preview 3 được nhập từ `usage.json` nếu chưa có `usage.tsv`. Bản JSON cũ được giữ nguyên. Khi đóng gói, Rust sinh `core.js` cho GNOME từ bảng nhãn, ngưỡng kéo và tốc độ cuộn chung.

## Khôi phục và kiểm thử

`keyra disable` tắt tiện ích, trả lại Super + Space và gỡ lớp phím đang dùng. `keyra caps-off` gỡ riêng ánh xạ Caps. Để gỡ gói chạy `sudo apt remove keyra` sau khi tắt.

Cần Rust stable hỗ trợ edition 2024 và let-chains (1.88+), linker C, dpkg, libglib2.0-bin, Python GI, GTK 3, AT-SPI và Node.js 22+ cho bài thử JS. Từ thư mục gốc trên Ubuntu amd64:

```sh
sh linux/build-deb.sh
dpkg-deb -x target/keyra-ubuntu24.04-preview4_amd64.deb target/preview4-check
python3 linux/test_settings.py target/preview4-check
python3 linux/test_keyboard.py
python3 linux/test_scan.py
KEYRA_CORE="$PWD/target/release/keyra-linux" python3 linux/test_launcher.py
node linux/test_drag.mjs
```

Kiểm tra thêm trên GNOME 46 với touchpad thật, đặc biệt là đổi bộ gõ, bật lại Hyper và thao tác khi màn hình bị khóa.
