# Keyra trên Windows

## Chạy trên Windows x64

Cần Rust stable (edition 2024, MSVC), Visual Studio Build Tools với Desktop development with C++ và Windows SDK.

```powershell
cargo run --locked
```

Nhấn **Win+Space** để tìm ứng dụng và tệp, kể cả khi Hyper tắt. Gõ tên, chọn bằng **↑/↓**, nhấn **Enter** để mở. **Esc** hoặc nhấn lại **Win+Space** để đóng. Trong lúc Keyra chạy, tổ hợp này thay thế chức năng chuyển bộ gõ của Windows.

Mặc định chỉ tìm ứng dụng trong AppsFolder của Windows. Có thể gõ tắt, ví dụ `vsc` cho Visual Studio Code. Keyra không truy vấn Windows Search hay quét ổ đĩa.

Khi chưa gõ, Keyra ưu tiên ứng dụng và tệp hay dùng. Khi tìm, tên khớp hoàn toàn luôn đứng đầu. Mặc định, Keyra ưu tiên đầu tên hoặc bí danh, chữ viết tắt rồi đến các từ phía sau. Gõ `vs`, `vsc`, `vs code` hoặc `vscode` để tìm Visual Studio Code. Có thể bỏ dấu tiếng Việt (`de an` → Đề án) hoặc bỏ bớt chữ (`slk` → Slack). Keyra dùng nucleo-matcher để chấm điểm các ký tự khớp theo thứ tự trong tên ứng dụng và tệp.

Keyra học riêng từng từ khóa sau khi mở hoặc chuyển cửa sổ thành công. Ví dụ, mặc định `ch` ưu tiên ChatGPT hơn Google Chrome. Nếu thường chọn Chrome bằng `ch`, Chrome có thể lên đầu cho riêng `ch`. Mỗi lượt dùng giảm một nửa trọng số sau 7 ngày.

Bí danh mặc định ở [config/aliases.txt](../config/aliases.txt). Tùy chỉnh tại `%LOCALAPPDATA%\Keyra\aliases.txt` (UTF-8), mỗi dòng dạng `gc=Google Chrome`. Bên phải là tên ứng dụng trong danh sách Windows, không phải đường dẫn hay lệnh. Ví dụ `vs=Visual Studio 2022` thay bí danh mặc định, `vs=` bỏ bí danh này. Dòng bắt đầu bằng # được bỏ qua. Tên khớp hoàn toàn đứng trước bí danh chính xác, sau đó mới xét lịch sử. Thoát và mở lại Keyra để áp dụng ngay.

Keyra lưu điểm chung và tối đa 512 cặp từ khóa–mục đã chọn trong `%LOCALAPPDATA%\Keyra\usage.tsv` trên máy. Gỡ tệp cũng xóa điểm của tệp đó. Để đặt lại toàn bộ lịch sử xếp hạng, thoát Keyra rồi xóa `usage.tsv`.

- **Enter** ưu tiên chuyển tới cửa sổ hoặc tab đang mở, khôi phục cửa sổ nếu đang thu nhỏ. Nếu không tìm thấy, Keyra mở ứng dụng hoặc tệp.
- **Ctrl + Enter** trong ô tìm kiếm yêu cầu mở mới mục đang chọn, bỏ qua việc tìm cửa sổ cũ. Keyra dùng lệnh mở cửa sổ mới cho các ứng dụng được hỗ trợ như VS Code, Chrome, Edge và Firefox. Với các mục khác, Windows xử lý lệnh mở; ứng dụng chỉ cho phép một cửa sổ có thể dùng lại cửa sổ cũ. Thao tác này không tạo bản sao tệp.
- **Đang mở**: Keyra kiểm tra lại các dòng đang hiển thị sau khoảng 2 giây, dừng khi đóng bảng. Ngoài tiêu đề và đường dẫn lúc khởi chạy, Keyra có thể nhận diện tab nền nếu trình soạn thảo hoặc trình đọc PDF cung cấp đường dẫn đầy đủ và cho phép chọn tab. Với cửa sổ Office, Keyra còn kiểm tra tiến trình nào đang giữ tệp khi tiêu đề phù hợp. Nếu không xác định được cửa sổ, Keyra dùng ứng dụng mặc định. Nhấn Esc để hủy trong lúc tìm.
- Chọn biểu tượng thư mục **Quản lý tệp** (Tab → Enter từ ô tìm kiếm), sau đó **+ Thêm tệp** để chọn một hoặc nhiều tệp. Chọn **←** để quay lại. Xem thêm [quy tắc giao diện](../design.md).
- Bấm **Gỡ** cạnh tệp để bỏ đường dẫn khỏi danh sách. Tệp gốc vẫn còn trên máy. Có thể dùng **Tab** / **Shift + Tab** để chọn nút rồi nhấn **Enter**.
- Danh sách đường dẫn được lưu tại `%LOCALAPPDATA%\Keyra\files.txt`. **Mất đường dẫn** nghĩa là không còn tìm thấy tệp ở vị trí đã lưu. Nếu đổi tên hoặc di chuyển tệp, gỡ đường dẫn cũ rồi thêm lại.

Để mở menu Keyra, bấm biểu tượng **K** trên khay hệ thống hoặc dùng **Win+B** và các phím mũi tên để tới K rồi nhấn Enter. Trong menu, nhấn **H** để bật/tắt Hyper, **F** để mở Hint Mode hoặc **Q** để thoát Keyra. **Esc** đóng menu. Khi Hyper tắt, mục F bị vô hiệu hóa.

### Hyper Key

Khi Keyra đang chạy, giữ **Caps Lock** và nhấn **H** để bật hoặc tắt Hyper. Khi Hyper tắt, Caps Lock đổi chữ hoa ngay lúc nhấn. Nếu nhấn tiếp H, Keyra gửi lại Caps Lock để khôi phục trạng thái chữ hoa trước đó. Thoát Keyra sẽ trả bàn phím về cho Windows. Menu biểu tượng **K** hiển thị trạng thái và phím tắt. Bạn cũng có thể mở menu K rồi nhấn **H**. Biểu tượng K chuyển từ xám sang xanh dương khi bật. Keyra nhớ lần bật/tắt gần nhất trong `%LOCALAPPDATA%\Keyra\hyper.txt`, kể cả khi tắt khẩn cấp. Khi truyền tệp cấu hình riêng, Keyra dùng `hyper` trong tệp và không thay đổi trạng thái đã lưu.

| Thao tác khi bật Hyper | Kết quả |
| --- | --- |
| Giữ Caps Lock + ↑ / ↓ | Cuộn lên / xuống |
| Giữ Caps Lock + F | Chọn theo nhãn |
| Giữ Caps Lock + vuốt một ngón | Bôi đen chữ, hoặc kéo như giữ chuột trái |
| Giữ Caps Lock một mình rồi thả | Không gửi phím |
| Ctrl+Alt+Backspace | Tắt Hyper khẩn cấp |

Nếu Caps Lock đang bật chữ hoa, tắt chữ hoa trước khi bật Hyper. Các phím chữ khác được chuyển đến ứng dụng đang dùng. Windows có thể chặn điều hướng vào ứng dụng có quyền cao hơn Keyra.

Để cài hoặc cập nhật, thoát Keyra, chạy `cargo build --release --locked` rồi `.\scripts\startup.ps1`. Script chép bản phát hành vào `%LOCALAPPDATA%\Keyra\keyra.exe` và tạo lối tắt đăng nhập trỏ đến đó. Chạy bản vừa cài để dùng ngay. Di chuyển dự án hoặc chạy `cargo clean` không làm mất bản cài. Dùng `.\scripts\startup.ps1 -Disable` để chỉ gỡ lối tắt đăng nhập.

Để giữ Win+Space cho Windows, thoát Keyra rồi dùng cấu hình riêng:

```powershell
Copy-Item config/default.toml keyra.toml
notepad keyra.toml
cargo run --locked -- keyra.toml
```

`shortcut` là phím mở tìm kiếm mặc định, ví dụ "Alt+Space" hoặc "Ctrl+Alt+K". Khi chạy không kèm tệp cấu hình, phím đã đổi trong màn **Phím tắt** được ưu tiên. Mặc định `commands = []`. Muốn thêm lại các mục mở nhanh trong menu khay hệ thống, đặt `commands = ["notepad", "calculator", "explorer"]` trong cấu hình riêng. Không truyền đường dẫn thì dùng cấu hình mặc định nhúng lúc build.

### Đổi phím tắt

Mở biểu tượng K ở khay hệ thống rồi chọn **Phím tắt**, hoặc mở tìm kiếm và gõ "phím tắt". Dùng ↑/↓ chọn dòng, nhấn **Enter** rồi nhấn phím mới. Keyra áp dụng ngay, không cần khởi động lại.

| Dòng | Phím nhận | Mặc định |
| --- | --- | --- |
| Mở tìm kiếm | Một phím kèm Ctrl, Alt hoặc Win | Win + Space |
| Chọn theo nhãn, Bật / tắt Hyper, Cuộn lên, Cuộn xuống | Một phím sau Caps, không kèm phím bổ trợ | F, H, ↑, ↓ |

- Phím dùng được: chữ A–Z, số 0–9, bốn mũi tên, Space và F1–F12.
- **Esc** hủy lần đổi, **Backspace** trả dòng đang chọn về mặc định, nút **Mặc định** trả tất cả.
- Bốn phím sau Caps không được trùng nhau. Nếu Windows hoặc ứng dụng khác đang giữ phím mở tìm kiếm mới, Keyra giữ phím cũ và báo ở chân bảng.
- Phím Caps Lock, Esc và Ctrl + Alt + Backspace (tắt Hyper khẩn cấp) không đổi được.
- Phím được lưu tại `%LOCALAPPDATA%\Keyra\keys.txt`. Khi chạy kèm tệp cấu hình riêng, thay đổi chỉ có hiệu lực trong phiên đó.

Bảng hướng dẫn giữ Caps, menu khay và thông báo của Hint Mode hiển thị theo phím đang dùng. Các phần dưới đây ghi phím mặc định.

### Bảng phím tắt và cuộn trang

Giữ riêng **Caps Lock** khoảng 600 ms để xem bảng phím tắt. Tiếp tục giữ Caps và nhấn ↑/↓ (cuộn) hoặc F (hiện nhãn) để thực hiện ngay. Thả Caps để đóng bảng. Sau khi chọn nhãn tím, nếu vẫn giữ Caps, bạn có thể nhấn ↑/↓ ngay để cuộn vùng vừa ghim.

**Smart Scroll:** Caps + ↑ cuộn lên, Caps + ↓ cuộn xuống. Nhấn nhanh gửi một nấc cuộn. Sau 220 ms, tốc độ cuộn tăng dần từ 7 lên 24 nấc/giây trong 1,8 giây. Thả phím để ngừng gửi lệnh cuộn. Khoảng cách thực tế tùy ứng dụng. Keyra không di chuyển chuột. Chạm riêng Caps Lock không gửi Esc.

Nếu ứng dụng không khai báo vùng cuộn cho danh sách bên cạnh (ví dụ danh sách chat), Keyra thử nhận diện khung chứa danh sách dài vượt cửa sổ và đặt nhãn tím ở góc trên bên trái của khung.

Keyra ưu tiên vùng đã ghim, sau đó là vùng có focus bàn phím, rồi vùng nội dung chính. Nếu không thấy vùng cuộn, Keyra thử gửi lệnh đến điều khiển đang có focus hoặc giữa cửa sổ hiện tại. Một số ứng dụng tự vẽ giao diện có thể không nhận lệnh này.

Muốn cuộn vùng khác, nhấn **Caps + F** rồi gõ **nhãn tím ↕** trên vùng cần cuộn. Vùng đã ghim có dấu **✓** khi mở lại bảng nhãn. Chọn lại để bỏ ghim hoặc chọn vùng khác để đổi. Ghim được lưu riêng cho từng cửa sổ trong phiên Keyra, không theo tab. Nếu bố cục thay đổi, có thể cần chọn lại.

### Dùng với touchpad

Khi Hyper bật, đặt con trỏ ở đầu đoạn chữ trong cửa sổ đang dùng. Khi con trỏ có dạng chữ I, **giữ Caps Lock, vuốt một ngón để bôi đen rồi thả Caps**. Không cần nhấn touchpad. Khi con trỏ đi được 5 pixel, Keyra bắt đầu kéo từ đúng vị trí lúc nhấn Caps. Đặt con trỏ ngay trước chữ đầu nếu kéo sang phải. Khi thả Caps, vùng chọn vẫn còn. Nhấn **Ctrl + C** nếu muốn sao chép. Giữ Caps đứng yên chỉ hiện hướng dẫn.

Khi con trỏ là **bàn tay** trên liên kết hoặc tên cuộc trò chuyện, giữ Caps và vuốt qua phần chữ cần chọn. Keyra yêu cầu ứng dụng chọn chữ trực tiếp, không nhấp vào liên kết. Nếu ứng dụng không phân biệt được hai đầu vùng chọn, Keyra không tự chọn cả liên kết. Nếu ứng dụng không hỗ trợ chọn chữ qua Windows UI Automation, thao tác này có thể không có tác dụng.

Trong **PowerShell hoặc Windows Terminal**, đặt con trỏ trong vùng lệnh rồi giữ Caps và vuốt, kể cả khi con trỏ là mũi tên. Cửa sổ console cổ điển cần bật **Properties → Options → QuickEdit Mode** để kéo chọn. Keyra không tự gửi Ctrl + C khi thả Caps.

Ở những chỗ khác trong cửa sổ đang dùng, giữ Caps và vuốt hoạt động như **giữ chuột trái**: chọn vùng ô trong Excel, kéo tệp, kéo thanh trượt hoặc di chuyển cửa sổ. Ngoài vùng chữ, con trỏ phải đi 12 pixel mới bắt đầu kéo để tránh kéo nhầm khi lỡ chạm touchpad. Thả Caps để thả. Nếu bấm phím khác trong lúc đang kéo, Keyra thả ngay tại vị trí hiện tại. Keyra bỏ qua ô mật khẩu và lúc con trỏ đang bị ẩn; hãy di chuyển con trỏ cho hiện lại rồi giữ Caps.

Thao tác này cũng dùng được với chuột. Vuốt hai ngón và **Caps + ↑/↓** vẫn cuộn như cũ.

### Hint Mode

Nếu bộ quét bận, mất kết nối hoặc quá thời gian, Keyra báo riêng để bạn thử lại. “Không có nhãn” nghĩa là đã quét xong nhưng danh sách trống. Xem [cách đọc log](debugging.md).

Bạn có thể bấm F ngay. Khi con trỏ có thể dùng để bôi đen, Keyra chờ 32 ms (50 ms với con trỏ bàn tay) trước khi quét sớm để ưu tiên thao tác vuốt. Ở vị trí khác Keyra có thể quét ngay. Bấm F trong lúc chờ vẫn quét ngay. Nếu bạn đang cuộn hoặc bôi đen liên tiếp, Keyra bỏ qua bước quét sớm trong 3 giây sau lần giữ Caps trước. Khi giữ Caps đến lúc hiện hướng dẫn, Keyra cũng chuẩn bị nhãn. Nếu đóng bằng Esc rồi mở lại trong 1,5 giây, Keyra có thể dùng lại nhãn khi cửa sổ và bố cục vẫn giữ nguyên. Khi Windows báo bố cục thay đổi, Keyra ẩn nhãn cũ và quét lại sau khi giao diện ổn định. Hãy gõ mã mới sau khi nhãn hiện lại. Mã nhãn gõ sớm trong khi quét có thể được thực hiện ngay khi có kết quả, trong tối đa 500 ms. Backspace xóa mã, Esc hủy.

Bật Hyper bằng **Caps + H** nếu biểu tượng K đang xám. Trong cửa sổ cần thao tác, nhấn **Caps + F** rồi thả cả hai phím. Cũng có thể chọn **F** từ menu Keyra.

- Gõ chữ trên nhãn vàng để nhấp chuột trái vào nút, liên kết hoặc ô nhập. Không cần Enter. Nếu mục đã di chuyển hoặc không thể chọn an toàn, Keyra hiện thông báo để bạn nhấn lại Caps + F.
- Nhãn tím chỉ đổi vùng cuộn. Bạn vẫn gõ được ở ô nhập cũ.
- Với nhãn hai chữ, sau phím đầu chỉ còn các chữ tiếp theo có thể chọn. **Backspace** hiện lại mọi nhãn, **Esc** hủy.
- Keyra lọc điểm bị cửa sổ khác hoặc thông báo, menu, hộp thoại che khi Windows nhận diện được các lớp đó. Keyra hiện tối đa 400 nhãn qua Windows UI Automation trên màn hình chứa cửa sổ đang dùng. Khi đổi cửa sổ hoặc di chuyển cửa sổ, mở lại Hint Mode. Nếu thiếu nhãn, nhấn Esc rồi dùng touchpad.

## Kiểm tra và đóng gói

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked
```

Chạy target/release/keyra.exe để dùng không có console. Xem [kiến trúc](architecture.md).
