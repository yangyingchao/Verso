**Library & Home pagination density — chờ owner review**

Follow-up trong cùng correction session, trên native 3e6f089d64bc5400f45be4701d215819749e8288.

Nguyên nhân là capacity cố định tối đa 4 hàng Landscape / 8 hàng Portrait, sau đó dùng chung capacity cho mọi trang dựa trên chunk tốn nhiều khoảng nhóm nhất. Các hàng có thể vừa vẫn bị chuyển sang trang sau.

Màn Library & Home hiện tính range riêng cho từng trang từ thứ tự controls thực tế. Giữ hàng 44 px, khoảng nhóm 8 px, không kéo giãn hàng. Nhóm được phép tiếp tục ở trang sau, không mang theo khoảng trống đầu nhóm. Footer 44 px vẫn neo đáy khi có nhiều trang. Trang duy nhất dùng hành vi ẩn pagination hiện có. Search focus/restore tra trang từ range thực tế.

| Thư mục | Orientation | Trước | Sau |
| --- | --- | --- | --- |
| 1 | Portrait | 2 | 1 |
| 1 | Landscape | 3 | 2 |
| 8 | Portrait | 3 | 2 |
| 8 | Landscape | 4 | 3 |

Không hardcode số trang. Kiểm thử dùng 1, 2, 8, 13 thư mục, xác nhận mọi control xuất hiện đúng thứ tự đúng một lần, đầy đủ bounds và target. Mỗi trang đã nhận mọi hàng kế tiếp có thể vừa. Giá trị settings trước/sau giống nhau. Các kiểm thử Settings owner và Search/restore liên quan đều đạt, tổng 10 ca. Clippy nghiêm ngặt, desktop build, formatting và diff check đạt.

Ảnh native đầy đủ ở [before](before) và [after](after), 1236 × 1648 / 1648 × 1236. Đã xem trực tiếp trang Portrait chứa đủ controls và cả hai trang Landscape của fixture một thư mục. [Tờ đối chiếu](comparison.jpg) thể hiện trang đầu từng fixture, kèm số trang tổng. [Kết quả](results.json), [kiểm thử](tests.log), [Clippy](clippy.log) và [build](build.log) được giữ tại đây.

Chỉ thay logic và test trong LibraryManagement, cùng hai script capture/comparison và evidence. Không đổi thứ tự settings, giá trị, persistence, source identity hoặc pagination của host khác. Các correction trước được giữ, không sửa canonical IDs hay feedback records. Không build ARM, tạo gói, cài Kindle, push hoặc release. Xác minh vật lý PPW5 vẫn chờ owner review.
