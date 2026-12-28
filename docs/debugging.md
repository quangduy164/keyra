# Chẩn đoán

## Windows

Thoát Keyra ở khay trước. Chạy từ PowerShell trong repo; dùng bản debug vì bản release thường không có console.

```powershell
$env:KEYRA_LOG = "debug"
cargo run --locked
# Sau khi thoát:
Remove-Item Env:KEYRA_LOG
```

Mặc định tắt tracing. Dùng `warn` nếu chỉ cần lỗi. Log mới ra stderr, không lưu tệp. Tìm theo tên luồng:

| Triệu chứng | Dấu hiệu | Kiểm tra |
| --- | --- | --- |
| Caps + F chậm | `keyra-uia`: `hint scan` (ms, số nhãn) hoặc `hint cache hit` | So sánh cùng cửa sổ, không cuộn giữa hai lần. Quét sớm có thể xảy ra trước khi nhấn F. |
| Không có nhãn | `queue full`, `worker disconnected` hoặc `hint scan timed out` | Quét lại khi cửa sổ ổn định. Nếu `labels=0` thì xem bộ lọc trong automation/visibility.rs. |
| Chọn lệch dòng | `drag started`: `link=true` dùng TextPattern, `false` dùng kéo chuột trái | So sánh với kéo chuột cùng điểm đầu và cuối. Ghi ứng dụng, tỷ lệ DPI và chiều kéo. |
| Enter không mở | `keyra-status` cho tệp, `keyra-app-lookup` cho app | `window lookup` đo µs dò cửa sổ. `COM init failed` có HRESULT; Ctrl + Enter bỏ qua bước dò. |

## Ubuntu

Chạy `keyra info`, xem log GNOME bằng `journalctl --user -b -f`. Thử riêng GTK và AT-SPI theo [hướng dẫn kiểm thử](testing.md). Với bài kiểm thử AT-SPI, đặt `KEYRA_LOG=debug` để worker ghi thời gian xử lý và số mục ra stderr. Không ghi nội dung chữ. Ctrl + Alt + Esc hoặc `keyra caps-off` khôi phục Caps Lock.
