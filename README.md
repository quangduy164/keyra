# Keyra

Launcher Windows điều khiển bằng bàn phím, viết bằng Rust và Win32.

## Chạy trên Windows x64

Cần Rust stable (edition 2024, MSVC), Visual Studio Build Tools với Desktop development with C++ và Windows SDK.

```powershell
cargo run --locked
```

Nhấn **Win+Space** để tìm ứng dụng và tệp, kể cả khi Hyper tắt. Gõ tên, chọn bằng **↑/↓**, nhấn **Enter** để mở. **Esc** hoặc nhấn lại **Win+Space** để đóng. Trong lúc Keyra chạy, tổ hợp này thay thế chức năng chuyển bộ gõ của Windows.

Mặc định chỉ tìm ứng dụng trong AppsFolder của Windows. Có thể gõ tắt, ví dụ `vsc` cho Visual Studio Code. Keyra không truy vấn Windows Search hay quét ổ đĩa.

Khi chưa gõ, Keyra ưu tiên ứng dụng và tệp hay dùng. Khi tìm, tên khớp hoàn toàn luôn đứng đầu. Mặc định, Keyra ưu tiên đầu tên hoặc bí danh, chữ viết tắt rồi đến các từ phía sau. Gõ `vs`, `vsc`, `vs code` hoặc `vscode` để tìm Visual Studio Code. Có thể bỏ dấu tiếng Việt (`de an` → Đề án) hoặc bỏ bớt chữ (`slk` → Slack). Keyra dùng nucleo-matcher để chấm điểm các ký tự khớp theo thứ tự trong tên ứng dụng và tệp.

Keyra học riêng từng từ khóa sau khi mở hoặc chuyển cửa sổ thành công. Ví dụ, mặc định `ch` ưu tiên ChatGPT hơn Google Chrome. Nếu thường chọn Chrome bằng `ch`, Chrome có thể lên đầu cho riêng `ch`. Mỗi lượt dùng giảm một nửa trọng số sau 7 ngày.

Bí danh mặc định ở [config/aliases.txt](config/aliases.txt). Tùy chỉnh tại `%LOCALAPPDATA%\Keyra\aliases.txt` (UTF-8), mỗi dòng dạng `gc=Google Chrome`. Bên phải là tên ứng dụng trong danh sách Windows, không phải đường dẫn hay lệnh. Ví dụ `vs=Visual Studio 2022` thay bí danh mặc định, `vs=` bỏ bí danh này. Dòng bắt đầu bằng # được bỏ qua. Tên khớp hoàn toàn đứng trước bí danh chính xác, sau đó mới xét lịch sử. Thoát và mở lại Keyra để áp dụng ngay.

Keyra lưu điểm chung và tối đa 512 cặp từ khóa–mục đã chọn trong `%LOCALAPPDATA%\Keyra\usage.tsv` trên máy. Gỡ tệp cũng xóa điểm của tệp đó. Để đặt lại toàn bộ lịch sử xếp hạng, thoát Keyra rồi xóa `usage.tsv`.

- **Enter** ưu tiên chuyển tới cửa sổ hoặc tab đang mở, khôi phục cửa sổ nếu đang thu nhỏ. Nếu không tìm thấy, Keyra mở ứng dụng hoặc tệp.
- **Ctrl + Enter** trong ô tìm kiếm yêu cầu mở mới mục đang chọn, bỏ qua việc tìm cửa sổ cũ. Keyra dùng lệnh mở cửa sổ mới cho các ứng dụng được hỗ trợ như VS Code, Chrome, Edge và Firefox. Với các mục khác, Windows xử lý lệnh mở; ứng dụng chỉ cho phép một cửa sổ có thể dùng lại cửa sổ cũ. Thao tác này không tạo bản sao tệp.
- **Đang mở**: Keyra kiểm tra lại các dòng đang hiển thị sau khoảng 2 giây, dừng khi đóng bảng. Ngoài tiêu đề và đường dẫn lúc khởi chạy, Keyra có thể nhận diện tab nền nếu trình soạn thảo hoặc trình đọc PDF cung cấp đường dẫn đầy đủ và cho phép chọn tab. Với cửa sổ Office, Keyra còn kiểm tra tiến trình nào đang giữ tệp khi tiêu đề phù hợp. Nếu không xác định được cửa sổ, Keyra dùng ứng dụng mặc định. Nhấn Esc để hủy trong lúc tìm.
- Chọn biểu tượng thư mục **Quản lý tệp** (Tab → Enter từ ô tìm kiếm), sau đó **+ Thêm tệp** để chọn một hoặc nhiều tệp. Chọn **←** để quay lại. Xem thêm [quy tắc giao diện](design.md).
- Bấm **Gỡ** cạnh tệp để bỏ đường dẫn khỏi danh sách. Tệp gốc vẫn còn trên máy. Có thể dùng **Tab** / **Shift + Tab** để chọn nút rồi nhấn **Enter**.
- Danh sách đường dẫn được lưu tại `%LOCALAPPDATA%\Keyra\files.txt`. **Mất đường dẫn** nghĩa là không còn tìm thấy tệp ở vị trí đã lưu. Nếu đổi tên hoặc di chuyển tệp, gỡ đường dẫn cũ rồi thêm lại.

Để mở menu Keyra, bấm biểu tượng **K** trên khay hệ thống hoặc dùng **Win+B** và các phím mũi tên để tới K rồi nhấn Enter. Trong menu, nhấn **H** để bật/tắt Hyper, **F** để mở Hint Mode, **M** để mở Mouse Mode hoặc **Q** để thoát Keyra. **Esc** đóng menu. Khi Hyper tắt, hai mục F và M bị vô hiệu hóa.

### Hyper Key

Khi Keyra đang chạy, giữ **Caps Lock** và nhấn **H** để bật hoặc tắt Hyper. Khi Hyper tắt, Caps Lock đổi chữ hoa ngay lúc nhấn. Nếu nhấn tiếp H, Keyra gửi lại Caps Lock để khôi phục trạng thái chữ hoa trước đó. Thoát Keyra sẽ trả bàn phím về cho Windows. Menu biểu tượng **K** hiển thị trạng thái và phím tắt. Bạn cũng có thể mở menu K rồi nhấn **H**. Biểu tượng K chuyển từ xám sang xanh dương khi bật. Keyra nhớ lần bật/tắt gần nhất trong `%LOCALAPPDATA%\Keyra\hyper.txt`, kể cả khi tắt khẩn cấp. Khi truyền tệp cấu hình riêng, Keyra dùng `hyper` trong tệp và không thay đổi trạng thái đã lưu.

| Thao tác khi bật Hyper | Kết quả |
| --- | --- |
| Giữ Caps Lock + ↑ / ↓ | Cuộn lên / xuống |
| Giữ Caps Lock + F | Chọn theo nhãn |
| Giữ Caps Lock + V | Bôi đen và sao chép chữ |
| Giữ Caps Lock + W / A / S / D | Lên / trái / xuống / phải, có lặp |
| Giữ Caps Lock một mình rồi thả | Không gửi phím |
| Ctrl+Alt+Backspace | Tắt Hyper khẩn cấp |

Nếu Caps Lock đang bật chữ hoa, tắt chữ hoa trước khi bật Hyper. Tổ hợp khác vẫn chuyển phím đi và hủy Esc. Windows có thể chặn điều hướng vào ứng dụng có quyền cao hơn Keyra.

Để cài hoặc cập nhật, thoát Keyra, chạy `cargo build --release --locked` rồi `.\scripts\startup.ps1`. Script chép bản phát hành vào `%LOCALAPPDATA%\Keyra\keyra.exe` và tạo lối tắt đăng nhập trỏ đến đó. Chạy bản vừa cài để dùng ngay. Di chuyển dự án hoặc chạy `cargo clean` không làm mất bản cài. Dùng `.\scripts\startup.ps1 -Disable` để chỉ gỡ lối tắt đăng nhập.

Để giữ Win+Space cho Windows, thoát Keyra rồi dùng cấu hình riêng:

```powershell
Copy-Item config/default.toml keyra.toml
notepad keyra.toml
cargo run --locked -- keyra.toml
```

Đổi shortcut thành "Alt+Space" hoặc "Ctrl+Alt+Space" nếu cần. Mặc định `commands = []`. Muốn thêm lại các mục mở nhanh trong menu khay hệ thống, đặt `commands = ["notepad", "calculator", "explorer"]` trong cấu hình riêng. Không truyền đường dẫn thì dùng cấu hình mặc định nhúng lúc build.

### Bảng phím tắt và cuộn trang

Giữ riêng **Caps Lock** khoảng 600 ms để xem bảng phím tắt. Tiếp tục giữ Caps và nhấn W/A/S/D (mũi tên), ↑/↓ (cuộn) hoặc F (hiện nhãn) để thực hiện ngay. Thả Caps để đóng bảng. Sau khi chọn nhãn tím, nếu vẫn giữ Caps, bạn có thể nhấn ↑/↓ ngay để cuộn vùng vừa ghim.

**Smart Scroll:** Caps + ↑ cuộn lên, Caps + ↓ cuộn xuống. Nhấn nhanh gửi một nấc cuộn. Sau 220 ms, tốc độ cuộn tăng dần từ 7 lên 24 nấc/giây trong 1,8 giây. Thả phím để ngừng gửi lệnh cuộn. Khoảng cách thực tế tùy ứng dụng. Keyra không di chuyển chuột. Chạm riêng Caps Lock không gửi Esc.

Nếu ứng dụng không khai báo vùng cuộn cho danh sách bên cạnh (ví dụ danh sách chat), Keyra thử nhận diện khung chứa danh sách dài vượt cửa sổ và đặt nhãn tím ở góc trên bên trái của khung.

Keyra ưu tiên vùng đã ghim, sau đó là vùng có focus bàn phím, rồi vùng nội dung chính. Nếu không thấy vùng cuộn, Keyra thử gửi lệnh đến điều khiển đang có focus hoặc giữa cửa sổ hiện tại. Một số ứng dụng tự vẽ giao diện có thể không nhận lệnh này.

Muốn cuộn vùng khác, nhấn **Caps + F** rồi gõ **nhãn tím ↕** trên vùng cần cuộn. Vùng đã ghim có dấu **✓** khi mở lại bảng nhãn. Chọn lại để bỏ ghim hoặc chọn vùng khác để đổi. Ghim được lưu riêng cho từng cửa sổ trong phiên Keyra, không theo tab. Nếu bố cục thay đổi, có thể cần chọn lại.

Đặt `extended_shortcuts = true` trong cấu hình riêng nếu muốn dùng lại Caps + M (chuột), R/T (đầu/cuối), Z/X (lùi/tiến), Shift + ↑/↓ (cuộn nhanh) và chạm Caps để gửi Esc.

### Mouse Mode

Khi Hyper bật, mở menu từ biểu tượng **K** và nhấn **M**. Thanh hướng dẫn hiện cuối màn hình. Trong chế độ này dùng các phím sau **không cần giữ Caps Lock**:

| Phím | Thao tác |
| --- | --- |
| W / A / S / D | Lên / trái / xuống / phải; giữ hai hướng để đi chéo |
| Shift / Ctrl | Tăng tốc / chính xác từng pixel |
| Q / E | Click trái / phải |
| Space | Giữ để kéo bằng WASD, thả để đặt xuống |
| Esc | Nhả chuột nếu đang kéo và về chế độ bàn phím |

### Chọn văn bản

Nhấn **Caps + V**, thả cả hai phím rồi gõ nhãn cạnh đoạn chữ. Nhấn **Enter** để sao chép và thoát, sau đó dùng **Ctrl + V** để dán. **Esc** đóng chế độ mà không ghi vào clipboard. Nếu ứng dụng hỗ trợ bôi đen, vùng chọn có thể vẫn còn sau khi thoát.

| Khi đã chọn đoạn | Thao tác |
| --- | --- |
| W / S | Dịch đầu vùng chọn về trước / sau một ký tự |
| A / D | Dịch cuối vùng chọn về trước / sau một ký tự |
| Space rồi gõ nhãn thứ hai | Chọn từ đầu đoạn trước đến cuối đoạn sau trong cùng tài liệu, ví dụ nhiều dòng code |
| L | Chuyển giữa chữ và địa chỉ nếu liên kết cung cấp URL HTTP(S) |
| Backspace | Xóa phím nhãn hoặc quay lại danh sách nhãn |

Cuối màn hình hiển thị phần đầu đoạn đang chọn. Khi điều chỉnh, Keyra chỉ yêu cầu tối đa 128 đơn vị UTF-16. Nhấn Enter để đọc và kiểm tra toàn bộ vùng chọn trước khi sao chép văn bản thuần. Mỗi nhãn là một vùng chữ do ứng dụng cung cấp, có thể là cả ô nhập. Keyra bỏ qua ô mật khẩu mà Windows nhận diện. Ảnh, PDF dạng ảnh và ứng dụng không hỗ trợ Windows UI Automation TextPattern có thể không chọn được chữ.

### Hint Mode

Bạn có thể bấm F ngay. Nếu vừa dùng nhãn trong 30 giây qua, lần giữ Caps kế tiếp sẽ chuẩn bị nhãn sau khoảng 25 ms. Khi giữ Caps đến lúc hiện hướng dẫn, Keyra cũng chuẩn bị nhãn. Nếu đóng bằng Esc rồi mở lại trong 1,5 giây, Keyra có thể dùng lại nhãn khi cửa sổ và bố cục vẫn giữ nguyên. Mã nhãn gõ sớm trong khi quét có thể được thực hiện ngay khi có kết quả, trong tối đa 500 ms. Backspace xóa mã, Esc hủy.

Bật Hyper bằng **Caps + H** nếu biểu tượng K đang xám. Trong cửa sổ cần thao tác, nhấn **Caps + F** rồi thả cả hai phím. Cũng có thể chọn **F** từ menu Keyra.

- Gõ chữ trên nhãn vàng để click nút, liên kết hoặc đặt focus vào ô nhập. Không cần Enter. Nếu mục đã di chuyển hoặc không thể chọn an toàn, Keyra hiện thông báo để bạn nhấn lại Caps + F.
- Nhãn tím chỉ đổi vùng cuộn. Bạn vẫn gõ được ở ô nhập cũ.
- Với nhãn hai chữ, sau phím đầu chỉ còn các chữ tiếp theo có thể chọn. **Backspace** hiện lại mọi nhãn, **Esc** hủy.
- Keyra đọc tối đa 400 mục qua Windows UI Automation trên màn hình chứa cửa sổ đang dùng. Khi đổi cửa sổ hoặc di chuyển cửa sổ, mở lại Hint Mode. Nếu thiếu nhãn, nhấn Esc rồi chọn Mouse trong menu.

## Kiểm tra và đóng gói

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked
```

Chạy target/release/keyra.exe để dùng không có console. Xem [kiến trúc](docs/architecture.md).
