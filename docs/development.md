# Môi trường phát triển

Chạy lệnh tại thư mục chứa `Cargo.lock`, dùng Rust stable edition 2024. Để kiểm tra logic chung trên cả hai hệ: `cargo test --locked -p keyra-core`.

## Windows

Cài Visual Studio Build Tools với Desktop development with C++ và Windows SDK. Thoát bản đang chạy bằng menu khay để tránh tranh phím. `cargo run --locked` dùng cấu hình mặc định; `cargo run --locked -- keyra.toml` nạp file riêng. Xem [cài bản release và tự khởi động](windows.md).

## Ubuntu

Xem [thư viện cần cài và cách đóng gói](../linux/README.md). Chạy riêng GTK bằng `cargo run --locked -p keyra-linux -- launcher`. Khi thay logic phím hoặc ngưỡng dùng chung, chạy lại `sh linux/build-deb.sh` để sinh dữ liệu GJS.

## Khi sửa tính năng

Chạy [kiểm thử](testing.md) trên hệ bị ảnh hưởng. Khi thêm worker Windows, đặt tên luồng, xác định ai đóng kênh, xử lý yêu cầu cũ và trả lỗi rõ ràng khi không thể phục vụ. Xem [chẩn đoán](debugging.md).
