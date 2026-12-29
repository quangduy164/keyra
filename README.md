# Keyra

Keyra dùng chung Rust Core cho Windows và Ubuntu. Windows dùng Win32, Ubuntu dùng GNOME Shell, GTK4 (gtk-rs) và AT-SPI.

| Thao tác | Windows | Ubuntu 24.04 GNOME 46 |
| --- | --- | --- |
| Tìm ứng dụng và tệp đã thêm | Win + Space | Super + Space |
| Chuyển đến mục đang mở / yêu cầu mở mới | Enter / Ctrl + Enter | Enter / Ctrl + Enter |
| Bật hoặc tắt Hyper | Caps + H | Caps + H |
| Chọn nhãn / cuộn | Caps + F / Caps + ↑↓ | Caps + F / Caps + ↑↓ |
| Bôi đen, không tự copy | Giữ Caps và vuốt | Giữ Caps và vuốt |
| Đổi phím tắt | Màn Phím tắt trong launcher | Màn Phím tắt trong launcher |
| Kéo như giữ chuột trái (ô Excel, tệp, thanh trượt) | Giữ Caps và vuốt ngoài vùng chữ | Chưa hỗ trợ |

## Chạy trên Windows x64

Cần Rust stable (edition 2024, MSVC), Visual Studio Build Tools với Desktop development with C++ và Windows SDK.

```powershell
cargo run --locked
```

Nhấn **Win+Space** để tìm ứng dụng và tệp, kể cả khi Hyper tắt. Gõ tên, chọn bằng **↑/↓**, nhấn **Enter** để mở. **Esc** hoặc nhấn lại **Win+Space** để đóng. Trong lúc Keyra chạy, tổ hợp này thay thế chức năng chuyển bộ gõ của Windows.

Mặc định chỉ tìm ứng dụng trong AppsFolder của Windows. Có thể gõ tắt, ví dụ `vsc` cho Visual Studio Code. Keyra không truy vấn Windows Search hay quét ổ đĩa.

[Cài đặt, phím tắt, bí danh và quản lý tệp trên Windows](docs/windows.md)

## Ubuntu 24.04 LTS · GNOME 46 Wayland (Preview 8)

[Hướng dẫn cài đặt, cập nhật và kiểm thử Ubuntu](linux/README.md). Đóng gói trên Ubuntu bằng `sh linux/build-deb.sh`. Từ thư mục chứa gói amd64:

```sh
sudo apt install ./keyra-ubuntu24.04_amd64.deb
keyra prepare
```

Đăng xuất rồi đăng nhập lại. Chạy `keyra enable`, `keyra caps-on` rồi `keyra info` bằng tài khoản thường. Dùng Super + Space, Caps + F, Caps + vuốt, Caps + ↑/↓ và Caps + H.

## Phát triển

- [Kiến trúc](docs/architecture.md) · [Giao diện](design.md) · [Môi trường phát triển](docs/development.md)
- [Chẩn đoán](docs/debugging.md) · [Kiểm thử](docs/testing.md)
- Đo hiệu năng: [Windows](docs/benchmark-windows.md) · [Ubuntu](docs/benchmark-linux.md)
- [Thay đổi](CHANGELOG.md) · [Việc tiếp theo](docs/roadmap.md)
