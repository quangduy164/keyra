# Quy ước làm việc với Keyra

- Đọc [kiến trúc](docs/architecture.md) để tìm module và [kiểm thử](docs/testing.md) để chọn bài kiểm tra.
- Logic dùng chung đặt trong `keyra-core`, không gọi API hệ điều hành ở đó. Giữ COM trong luồng tạo đối tượng. Không chờ I/O trong hook.
- Giữ stdout của `keyra --scan` và `keyra launcher --shell` cho JSON. Không sửa tay `core.js` do Rust sinh khi đóng gói.
- Không ghi nội dung nhập, đường dẫn cá nhân hoặc chữ được chọn vào log. Không đưa dữ liệu trong thư mục cấu hình người dùng vào fixture.
- Khi đổi phím, cập nhật hướng dẫn của hệ tương ứng và menu. Khi thay đổi hiệu năng, ghi dữ liệu đầu vào, bản build và cách đo; tách số đo quét, vẽ và thực thi.
