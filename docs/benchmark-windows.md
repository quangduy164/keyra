# Keyra Windows: đo phản hồi và kiểm tra lớp che

So sánh hai bản release trên cùng máy, cùng mã đo. Các số dưới đây là trung vị / P95 (ms) của một cặp chạy, không phải cam kết trên mọi trang.

| Thao tác | Trước | Sau |
| --- | ---: | ---: |
| F đến khi vẽ nhãn, bấm liền Caps | 93,48 / 97,22 | 93,18 / 99,73 |
| F đến khi vẽ nhãn, giữ Caps trước khoảng 100 ms | 16,57 / 32,45 | 13,36 / 16,75 |
| Enter ứng dụng: thời gian chặn giao diện | 0,242 / 0,363 | 0,004 / 0,010 |
| Enter ứng dụng: tổng thời gian dò | 0,242 / 0,364 | 0,268 / 1,741 |
| Enter tệp: thời gian chặn giao diện | 0,266 / 0,452 | 0,029 / 0,045 |
| Enter tệp: tổng thời gian dò | 39,444 / 52,223 | 30,939 / 36,579 |

Chạy từng lệnh riêng, không build song song khi đo:

```powershell
$env:KEYRA_BENCH_HWND = '<HWND thập phân của cửa sổ phía trước>'
cargo test --release --locked -p keyra-windows bench_hint_paint -- --ignored --nocapture
cargo test --release --locked -p keyra-windows bench_enter_lookup -- --ignored --nocapture
```

- Nhãn: 2 lượt làm nóng rồi 20 mẫu mỗi trường hợp. Chrome, cùng cửa sổ, 116 nhãn gồm 1 vùng cuộn. Loại lượt đổi cửa sổ hoặc thay đổi số nhãn. Mỗi vòng bỏ cache cũ, cho phép quét trước trong lần giữ Caps hiện tại. Đồng hồ bắt đầu khi xử lý F và dừng sau UpdateWindow, không tính bàn phím vật lý, thời gian giữ trước F hay trình tổng hợp màn hình. Bấm liền chưa cải thiện rõ và P95 tăng nhẹ.
- Enter: 2 lượt làm nóng rồi 30 mẫu mỗi loại. Mục giả không có cửa sổ khớp, dừng trước khi khởi chạy. Tổng thời gian gồm cả chờ worker. Độ trễ dò tệp còn phụ thuộc các trình soạn thảo đang mở. Không suy ra ứng dụng khởi động nhanh hơn.
- Kiểm tra riêng: mở [trang thử thông báo](../crates/keyra-windows/tests/notification.html) trong Chrome, để trang không bị che, đặt lại KEYRA_BENCH_HWND, chạy `cargo test --release --locked -p keyra-windows verify_notification -- --ignored --nocapture`. Kiểm tra danh tính nút phía trên và nút ngoài thông báo, kể cả khi hai nút trùng tâm. Không nhấp vào nút nào.
