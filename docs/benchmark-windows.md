# Keyra Windows: đo phản hồi và kiểm tra lớp che

## Đo tài nguyên và độ trễ sau khi sửa Caps

Chạy tại thư mục dự án với đúng một Keyra đang hoạt động. Mặc định [benchmark.ps1](../scripts/benchmark.ps1) chỉ lấy mẫu tiến trình đang chạy. Các tùy chọn khác dùng binary test release từ **mã nguồn hiện tại**, chạy lần lượt sau khi đo RAM. Dùng `-SkipIdle` nếu chỉ cần các bài thử trong binary test.

```powershell
.\scripts\benchmark.ps1 -Seconds 15
.\scripts\benchmark.ps1 -SkipIdle -Memory
.\scripts\benchmark.ps1 -Rank -Launcher
.\scripts\benchmark.ps1 -SkipIdle -CheckGestures
.\scripts\benchmark.ps1 -Window $hwnd -Paint -Scroll
```

- Để so hai bản, khởi động lại từng bản, chờ khoảng 10 giây, không mở launcher, không thao tác trong 15 giây lấy mẫu. Ghi hash, không build hoặc benchmark khác cùng lúc. CPU tính trên một lõi; working set là bộ nhớ cư trú bao gồm trang dùng chung, private bytes là bộ nhớ cam kết riêng. Hai số này không cộng được.
- `-CheckGestures` mở cửa sổ một nút, di chuyển nút 170 px, sau đó thử kéo giữa từ trong ô EDIT tạm. `-Launcher` hiện và ẩn launcher thử. Chạy từ PowerShell đang có tiêu điểm và không thao tác trong khi đo. Nếu báo lỗi focus, bỏ lượt đó. Có thể chạy riêng `cargo test --release --locked -p keyra-windows verify_hint_refresh -- --ignored` và `cargo test --release --locked -p keyra-windows native_caps_swipe -- --ignored`. Chạy lại với Windows Scale 100%, 125%, 150% để so sánh; test không tự đổi cài đặt.
- `$hwnd` là handle thập phân của cửa sổ đang ở phía trước. Chọn cửa sổ có nội dung cuộn khi dùng `-Scroll`. `-Paint` vẽ nhãn thật, không click. Đo trên cùng nội dung và số nhãn. Không dùng một lượt dữ liệu đang thay đổi để kết luận cache chính xác.

### Số đo cục bộ Windows x64

| Sau khởi động, cùng quy trình, 15 mẫu | Trước (9a9ab0a) | Sau |
| --- | ---: | ---: |
| Working set TB (MiB) | 21,25 | 21,15 |
| Private bytes TB (MiB) | 4,59 | 4,46 |
| Luồng / handle cuối lượt | 13 / 323 | 10 / 321 |
| CPU tích lũy trong 15,19 giây (ms) | 0 | 0 |

Hai lần lấy mẫu không ghi nhận thêm thời gian CPU ở độ phân giải của bộ đếm Windows. Mức chênh RAM nhỏ, chưa kết luận tiết kiệm đáng kể. Không so với tiến trình đã mở launcher hoặc quét nhãn nhiều lần.

- Xếp hạng với 189 ứng dụng và 1.000 tệp mẫu, 101 mẫu × 10 lượt: `vs` 94,99 / 131,24 µs, `report` 107,82 / 166,62 µs (trung vị / P95). Không bao gồm vẽ hay mở kết quả.
- Launcher, danh mục đã nạp: lần đầu từ lúc gửi WM_HOTKEY mô phỏng tới focus 21,61 ms, từ lúc gọi toggle tới vẽ xong 188,63 ms. Sau 3 lượt làm nóng, 31 mẫu trung vị / P95: focus 10,29 / 18,01 ms, mở và vẽ 13,50 / 20,16 ms, nhập ký tự c và vẽ 2,65 / 3,28 ms. Không tính bàn phím vật lý, hook hoặc compositor. Lần vẽ đầu vẫn chậm.
- ChatGPT, 103 nhãn gồm 2 vùng cuộn, 20 mẫu: F tới vẽ xong 108,16 / 115,30 ms khi bấm ngay; 12,57 / 14,51 ms khi đã quét trước 100 ms. Bài này không mô phỏng nhận dạng kiểu con trỏ ở thời điểm giữ Caps. Dò vùng cuộn 31 mẫu: 3,96 / 8,96 ms, không tính thời gian hiển thị nội dung sau khi cuộn.

## Kiểm tra sau khi chia module

Hai binary release, tracing tắt. Chạy `cargo test --release --locked -p keyra-windows --lib bench_launcher_rank -- --ignored --nocapture --test-threads=1` trước và sau, lưu binary thử nghiệm để chạy lần lượt A/B/B/A. Cùng 189 ứng dụng, mỗi truy vấn 101 mẫu × 10 lần. Số kết quả giống nhau cho cả 8 truy vấn ở cả hai kích thước danh sách. Dưới đây là trung vị / P95 (µs mỗi lần xếp hạng) của ba trường hợp:

| Truy vấn | A trước | B sau | B sau | A trước |
| --- | ---: | ---: | ---: | ---: |
| ch | 35,58 / 74,88 | 15,86 / 25,91 | 15,84 / 16,45 | 18,10 / 25,84 |
| vs | 36,29 / 84,77 | 17,27 / 19,61 | 16,97 / 21,03 | 18,74 / 24,83 |
| report + 1.000 tệp mẫu | 154,17 / 263,26 | 106,86 / 120,67 | 110,42 / 164,99 | 107,06 / 125,56 |

Lượt A đầu dao động nhiều. Chưa đủ bằng chứng kết luận nhanh hơn; không tính thời gian vẽ, tải icon hoặc mở tệp. Với `verify_fixture_tab` trên hai tab trùng tên, khác đường dẫn (30 lượt mỗi bản), kiểm tra và chọn tab từ cache mất 1,836 / 8,807 ms trước, 1,011 / 2,413 ms sau. Cả hai bản từ chối đường dẫn cũ và yêu cầu đã hủy.

## Sau khi tách luồng chọn chữ và lưu tạm danh sách tab

Trên cùng một liên kết Chrome, chạy xen kẽ ABBA trong một binary release. Cả hai trường hợp đều bắt đầu quét nhãn trước 30 ms, bỏ 4 lượt làm nóng, giữ 20 mẫu mỗi trường hợp. Đợi lượt quét kết thúc trước khi sang lượt tiếp theo. Mốc kết thúc là sau khi thử tìm điểm neo, không gọi Select. Đơn vị: trung vị / P95 (ms).

| Thao tác | Chung luồng | Tách luồng |
| --- | ---: | ---: |
| Chờ luồng | 123,24 / 164,86 | 0,05 / 0,06 |
| Chờ và dò điểm neo | 148,54 / 192,93 | 78,37 / 104,46 |

Chạy lại bằng lệnh `bench_selection_queue` bên dưới, với `separate=0` và `separate=1`. Đây là phép thử tranh chấp khi tác vụ quét **đã chạy**, không đo độ trễ toàn thao tác. Trong ứng dụng, trên con trỏ bàn tay, quét trước chờ 50 ms và được hủy nếu bắt đầu vuốt. Nhịp lấy tọa độ 16 ms không đảm bảo số khung hình thực tế. Chrome vẫn mất thời gian trả kết quả ngay cả sau khi tách luồng.

- Quét Chrome có 51 nút, 1 vùng cuộn, 12/12 cặp cùng kết quả: trung vị quét mới 71,98 ms, chờ sau 100 ms quét trước 0,071 ms, cache 0,005 ms. Notepad 14 nút và 1 vùng cuộn: 20,37 / 0,148 / 0,103 ms theo cùng thứ tự. Chưa tính vẽ; không so tỷ lệ tăng tốc với trang 187 nhãn.
- `verify_fixture_tab`: 30 lượt xác minh rồi chọn tab từ cache trên cửa sổ thử có hai tab cùng tên khác thư mục: trung vị 1,32 ms, P95 3,24 ms. Kiểm tra thêm đường dẫn cũ không khớp và yêu cầu đã hủy. Không so với quét mới 51 tab. `verify_live_status` đã kiểm tra nhận biết khi tạo và gỡ tệp.

## Đo trên bản có chọn chữ bằng con trỏ bàn tay, trước khi tách luồng

Bản Windows tại thời điểm đo trùng SHA-256 với `target/release/keyra.exe` (tiền tố `F43EF72F81D4`). Đo bằng test release, từng bài riêng. Không so trực tiếp với lần đo cũ bên dưới vì trang và số tab khác nhau. Đơn vị ms, P95 lấy theo thứ hạng làm tròn lên.

| Phép đo | Trung vị | P95 | Mẫu |
| --- | ---: | ---: | --- |
| Chờ luồng UI Automation khi không quét trước | 0,11 | 0,12 | 20 |
| Chờ luồng UI Automation khi đã gửi lệnh quét trước 30 ms | 15,72 | 42,13 | 20 |
| Chờ và dò vùng chữ, không quét trước | 9,99 | 11,82 | 20 |
| Chờ và dò vùng chữ, có quét trước | 20,15 | 46,00 | 20 |
| Dò tài liệu đang mở, 4 cửa sổ và 51 tab | 98,22 | 139,80 | 10 tiến trình × 3 lượt |
| F → vẽ 9 nhãn trên PowerShell, bấm liền | 19,70 | 25,35 | 20 |
| F → vẽ 9 nhãn trên PowerShell, giữ Caps trước 100 ms | 13,52 | 14,66 | 20 |
| Xếp hạng ch, 189 ứng dụng + 1.000 tệp mô phỏng | 0,110 | 0,121 | 101 nhóm × 10 lượt |
| Xếp hạng vs, cùng danh mục | 0,112 | 0,122 | 101 nhóm × 10 lượt |

**Chrome:** bài `bench_hint_scan` cho cùng 184 nút, 3 vùng cuộn, 12/12 cặp kết quả trùng nhau. Sau làm nóng, 11 mẫu mỗi trường hợp: quét mới 112,79 ms, đã quét trước khoảng 90 ms còn chờ 9,58 ms, lấy từ cache 0,004 ms (trung vị, chưa vẽ). Bài vẽ nhãn riêng có thay đổi số mục và có lượt mất điều kiện cửa sổ, không dùng để so sánh. Dò vùng cuộn lần đầu 9,76 ms, trung vị 9 lượt sau 1,04 ms, không tính cuộn nội dung.

**Bôi đen:** đo trên liên kết Chrome khác với trang 187 nhãn. Bản đo cũ so sánh bật và tắt quét trước, chạy xen kẽ ABBA, bỏ 4 lượt đầu. Hai mốc trong hàng đợi kẹp tác vụ SelectText; kênh tọa độ đã đóng nên không gọi Select, không đổi vùng chọn. Đây là chi phí chờ và thử tìm điểm neo, không chứng minh ứng dụng cho chọn chữ. Trước khi đo cần kiểm tra điểm có TextPattern hỗ trợ chọn và giữ nguyên trang. Hai điểm trên một số liên kết thanh bên cách nhau 24 px vẫn trả cùng vị trí chữ; phải kiểm tra riêng độ chính xác, không suy ra từ thời gian.

```powershell
$env:KEYRA_BENCH_HWND = '<HWND thập phân của cửa sổ phía trước>'
$env:KEYRA_BENCH_POINT = '<x>,<y>' # tọa độ màn hình vật lý trên chữ của liên kết
cargo test --release --locked -p keyra-windows --lib bench_selection_queue -- --ignored --nocapture
cargo test --release --locked -p keyra-windows --lib bench_hint_scan -- --ignored --nocapture
cargo test --release --locked -p keyra-windows --lib bench_scroll_lookup -- --ignored --nocapture
cargo test --release --locked -p keyra-windows --lib bench_launcher_rank -- --ignored --nocapture
cargo test --release --locked -p keyra-windows --lib bench_documents -- --ignored --nocapture
```

## So sánh trước đây trên trang 116 nhãn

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

## RAM của launcher · 500 lượt

Dùng `.\scripts\benchmark.ps1 -SkipIdle -Memory` trên Windows 11 x64 có desktop. Mỗi lần chạy tạo tiến trình test release riêng, nạp danh mục ứng dụng hệ thống, thay lịch sử xếp hạng bằng lịch sử rỗng và dùng 100 tệp TXT giả. Không mở ứng dụng, không ghi lịch sử. Cố định tỷ lệ 125%; hiện cửa sổ thử ngoài màn hình, không lấy focus. Mỗi lượt vẽ ba trạng thái qua WM_PRINT (mặc định, tìm chữ c, danh sách tệp), ẩn cửa sổ và xử lý hàng đợi. Bỏ 20 lượt đầu khi tính thời gian, đo 480 lượt còn lại. Đây là chi phí cả chu kỳ thử, không phải thời gian nhấn phím tới khung hình đầu.

Sau 500 lượt, bơm sự kiện 16 giây để timer 15 giây thật chạy. Cuối cùng mô phỏng thêm 20 lượt dọn cache bằng sự kiện timer trực tiếp, chờ 40 ms mỗi lần; phần này là thử áp lực, chưa đợi các luồng Windows nghỉ hẳn. Không so trực tiếp số đo của tiến trình thử với toàn bộ Keyra đang chạy có hook, khay hệ thống, Caps + F và bộ cuộn.

- `privateWS`: RAM riêng đang cư trú từ PROCESS_MEMORY_COUNTERS_EX2; `commit`: bộ nhớ cam kết riêng; `WS`: RAM đang cư trú gồm cả trang dùng chung. Đơn vị MiB, không cộng ba cột.
- `threads` tính cả nhóm luồng hệ thống trong tiến trình. `handles`, `GDI`, `USER` là số tài nguyên tại thời điểm lấy mẫu. So sánh nhiều lượt theo thứ tự đảo chiều và không chạy build đồng thời.

### Kết quả thử nghiệm giảm RAM (đã hoàn tác)

Keyra giữ cách triển khai A để ưu tiên độ mượt. B chỉ dùng để so sánh trong bảng dưới đây.

Windows x64, 189 ứng dụng. A là bản trước (có cùng bài đo), B là bản dùng font nhúng không sao chép, kết thúc luồng catalog sau khi đọc và chỉ tạo luồng ghi khi cần. Ba lần chạy mỗi bản theo thứ tự A/B/B/A/A/B. Bỏ riêng thử nghiệm tách hai đích vẽ vì không giảm RAM đáng kể. Dấu / trong mỗi ô ngăn cách ba lần chạy; cột cuối là trung vị của ba lần.

| Chỉ số | A | B | Trung vị A → B |
|---|---|---|---|
| RAM riêng lượt 500 (MiB) | 11,39 / 11,76 / 11,46 | 10,37 / 10,82 / 10,44 | 11,46 → 10,44 |
| RAM riêng sau nghỉ (MiB) | 8,68 / 8,87 / 9,04 | 7,00 / 7,88 / 7,49 | 8,87 → 7,49 |
| Commit sau nghỉ (MiB) | 13,15 / 13,41 / 15,54 | 11,33 / 12,41 / 12,68 | 13,41 → 12,41 |
| Luồng sau nạp danh mục | 11 / 11 / 11 | 9 / 9 / 9 | 11 → 9 |
| Luồng sau nghỉ | 37 / 38 / 34 | 34 / 34 / 37 | 37 → 34 |
| GDI lượt 500 | 45 / 45 / 45 | 45 / 45 / 45 | 45 → 45 |
| RAM riêng sau 20 lần ép dọn (MiB) | 9,78 / 9,96 / 11,58 | 11,04 / 10,92 / 11,07 | 9,96 → 11,04 |
| P50 mỗi chu kỳ (ms) | 23,36 / 18,03 / 38,40 | 28,51 / 18,39 / 19,07 | 23,36 → 19,07 |
| P95 mỗi chu kỳ (ms) | 33,17 / 31,37 / 51,26 | 50,33 / 39,04 / 47,84 | 33,17 → 47,84 |

RAM riêng giảm ở cả ba cặp sau 500 lượt và sau nghỉ. Khi ép dọn liên tục, trung vị lại cao hơn. Thời gian dao động, P95 xấu hơn ở hai trong ba cặp; chưa thể kết luận launcher nhanh hơn. Không thấy GDI tăng theo số lượt từ 20 đến 500. Bài thử ngắn không loại trừ rò rỉ dài hạn; không dùng các số trên làm mức RAM của toàn ứng dụng.
