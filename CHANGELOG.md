# Thay đổi của Keyra

## Chưa phát hành

- Windows: sửa lỗi Caps + vuốt bắt đầu lệch lên trên và sang trái khi Windows phóng to màn hình. Không tự chọn cả liên kết nếu không xác định được phần chữ.
- Windows: phân biệt lỗi quét, hàng đợi đầy, quá thời gian và kết quả không có nhãn. Khi không khởi tạo được COM, Enter báo lỗi thay vì đợi hết hạn hoặc tự mở thêm cửa sổ.
- Thêm [log tùy chọn trên Windows](docs/debugging.md). Không cần đổi cấu hình hoặc phím tắt.
- Tách xếp hạng và lịch sử trong Rust Core; chia nhỏ launcher Windows và GTK4, UI Automation, tìm kiếm và cuộn. Bổ sung kiểm tra tự động trên Windows và Ubuntu.
