# PPW5 — bounded final host integration

> Subsequent owner-authorized build/install: the scoped Web Books blocker was corrected at `a6d08838`; [fresh install report](../ppw5-fresh-install/README.md) records the new ARM identity, bootstrap admission and fresh USB installation. This report below retains its historical checkpoint result.

**Kết luận: HOLD / chưa READY FOR KINDLE BUILD.** Integration B1–B4 trên host
PASS; còn một blocker chức năng Web Books trên Kindle với thư mục được cấu hình
ngoài ngoại lệ `documents/epub`. Không sửa production, không mở lại visual.

Owner đã accept/close B1–B4 host, gồm native
`8b1327525cb457fa615fe6d1b988ad4e67aa76a2`. Đây là một checkpoint tích hợp bounded,
không phải acceptance ceremony mới. Physical PPW5 và đo startup B1.1 vẫn pending.

## Kết quả focused

- **54 test riêng biệt pass, 0 fail/ignored**: [49 integration/HTTP tests](evidence/focused.log),
  [3 D7/source-authority tests](evidence/d7.log), [2 Files ownership tests](evidence/files.log).
  Không chạy full workspace suite. One extra authority invocation duplicated a
  test and is not included in the count.
- Strict Clippy/typecheck `-p verso --all-targets -- -D warnings`, formatting,
  desktop debug build và Python syntax PASS: [logs](evidence/), [commands](commands.txt).
- **9 luồng native thật** trên data dùng một lần: hoàn tất Welcome → Library →
  Turning → Your page → Ready → Home; Library thấy hai thư mục đã cấu hình;
  vào thư mục Added và mở EPUB thật; chọn Landscape qua Top Drawer; normal Quit;
  khởi động lại Home, giữ nguyên JSON reading state và orientation; discovery
  sinh recommendation sau reading history; Library Transfer mở confirmation và
  Cancel trở về Library; Settings Library & Home đi tới trang cuối, không đổi value.
  [Machine-readable receipts](evidence/receipts.json).
- Reuse evidence đã accepted cho Page Layout Top/Bottom/Side và bố cục portrait/
  landscape ở [B4 cuối](../ppw5-batch4/orientation-composition/README.md).
  Seven Page Layout tests được chạy trong nhóm trên; không chụp lại catalog.
  Loading-cover relayout kiểm tra đúng book ID/path, cover và state; Settings
  selection/save/picker/pagination và cả 12 mapping Drawer đều được kiểm tra.
- Chỉ giữ ba ảnh native đại diện: [Reader sau xoay](evidence/reader-rotated.png),
  [Library Transfer confirmation](evidence/library-confirmation.png),
  [Settings trang cuối](evidence/settings-last.png). Không chỉnh hình ảnh/screen.

Runner sửa assumptions của harness trong quá trình chuẩn bị: `available` là page
bounds, không phải book count; main Library đang ở Folders nên phải vào folder
trước khi mở sách; PPW5 không sensor nên dùng manual Drawer, không ép sensor turn.
Các lần chưa tới đúng boundary không tính là kết quả PASS; receipts cuối chứa
chín luồng đã hoàn tất đúng. One direct authority-test invocation omitted the
canonical `TMPDIR=/private/tmp`; a macOS aliased temp path made its test-only
`at_open` helper omit the source receipt and fail its expectation. The corrected
canonical-path invocation passed; the final 3-test D7 run uses explicit TMPDIR.
Production requires canonical identity and was not changed to accommodate aliases.

## Web Transfer: phần đã sửa và blocker còn lại

`51849f86eb143ef330213ebb80d7f2dcf8ce79b8` đã sửa lỗi cũ **cho phạm vi
`/mnt/us/documents/epub`**; `6e7869b8` pin đúng executable cũ tương ứng. Câu thông báo
cũ không còn trong source hiện tại. Nhưng việc bỏ thông báo không đồng nghĩa mọi
configured writable folder đều được phép quản lý.

| Kindle path đã được owner cấu hình | Current source disposition |
| --- | --- |
| `/mnt/us/documents/epub` và thư mục con hợp lệ | Books-only exception có thể cho upload/delete khi Library enrollment, canonical identity, permissions, namespace và state authority đều đạt. Native management/Files không được mở quyền theo ngoại lệ này. |
| `/mnt/us/documents` — default discovery B1 | Read/discover được; mutation bị `protect_library_namespace` chặn. |
| `/mnt/us/documents/epub-redesign` hoặc thư mục khác dưới `documents` | Cũng bị chặn, dù được cấu hình và có quyền ghi thực tế. |
| Out-of-library, symlink, hidden/sidecar, system/state | Phải tiếp tục bị bảo vệ. Không dùng enrollment làm quyền ghi toàn cục. |

Bằng chứng source: `identity::writable` từ chối toàn `/mnt/us/documents`;
`identity::shared_book_source` chỉ nhận prefix-component `documents/epub`;
`protect_library_namespace` kết hợp đúng hai predicate này. B1
`shared_library_source` cho discovery rộng hơn nhưng được ghi rõ read-only.
Upload kiểm tra namespace trước khi đọc body và trước publish; Delete đi qua
validate_destination → checked selected-source admission → Books-only policy.
Vì vậy lỗi hiện tại có thể biểu hiện bằng refusal namespace, không nhất thiết
đúng nguyên văn câu báo cũ.

Đã thực thi HTTP server/API thật trên disposable host folders, không mock status:

- PUT upload vào documents và folder Added đã cấu hình → 201, bytes đúng và
  index được enroll. DELETE đúng selected book → 200, file/index/reading state
  được xóa; file hàng xóm nguyên vẹn; folder settings mở lại đúng.
- Folder ngoài Library → 403; mode 0555 chặn cả upload/delete, mode 0755 cho
  selected delete; thay configured roots và symlink đều bị từ chối.
- Collision/orphan-sidecar không overwrite; partial-publication uncertainty không
  giả báo thành công hoặc cho retry nhân bản; upload index update không cần rescan.
- Files API vẫn từ chối managed sources/sidecars/aliases/ancestors; source replacement
  không thừa hưởng quyền ghi. D7 stale delete, namespace lock, authority và Reader
  same-stamp source-replacement tests pass.

Host temporary paths không nằm tại `/mnt/us`; các HTTP PASS này **không chứng minh**
policy Kindle cho `documents/epub-redesign`. Chính restriction source trên cho thấy
blocker còn tồn tại. Không tạo `/mnt/us`, đổi mode sách owner hay đụng Kindle.

**Sửa nhỏ nhất cần làm trước RC:** mở ngoại lệ **chỉ tại Books API** cho root đã
cấu hình/canonical và có quyền write/search thật, sau khi loại system/entry assets,
sidecars và active state namespaces. Dùng cùng quyền scoped đó ở cả destination
admission và selected Delete; giữ source identity, BookWrite/acknowledgement,
failed-launch/recovery và upload revalidation. Với mọi shared configured folder,
phải giữ sidecar của reader khác và không sweep partial file không thuộc session.
Các owner cần đồng bộ là `platform/storage/admission.rs`, `transfer/books.rs`
(và stale-part ownership) và `library/files.rs` (shared sidecar policy); chỉ thêm
helper identity nếu cần. **Không** đổi global `writable`, Files, hay bỏ namespace
checks; chỉ thay `shared_book_source` bằng một predicate read-only rộng hơn là chưa
đủ an toàn. Checkpoint này chỉ xác định phạm vi fix, không tự mở rộng quyền.

Đây là blocker với **RC đáp ứng yêu cầu owner**; không phải lỗi compiler.
ARM có thể compile nhưng build lúc này sẽ mang theo refusal đã biết.

## Source integrity

[Ancestry](evidence/ancestry.json) xác nhận HEAD đầu checkpoint đúng `8b132752…`,
B1 `4d1eb352`, B1.1 `c657a80d`, B2 correction `04585ecd`, B3 correction `50427390`,
B4 cuối cùng, D7 `03269cef` và import shutdown `76ff21e2` đều là ancestor.
Production code trong checkpoint này giữ nguyên byte so với `8b132752…`.
D7 store/authority/FIFO, native management và Books/Files guards vẫn nguyên so với
pre-B1; accepted B4 chỉ thêm accessor lấy cover ở Reader lifecycle. B1.1 launcher
chỉ giữ instrumentation đã accepted, không thay handoff/pinning/locks/recovery.

[Preservation](evidence/preservation.json): 166 canonical IDs, 292 immutable feedback
records và NETWORK_UPDATES=false; catalog/ledger hashes không đổi. Owner Design
work và `.gitnexusignore` không được stage/chỉnh sửa. [Source/binary identity và
exact changed paths](evidence/source-identity.json).

## Minimum next build/install — chưa thực thi

1. Fix bounded Books permission mismatch trên, chạy focused positive/negative
   fixtures cho default documents + Added + shared sidecar/ownership; xác định
   source commit mới. Không dùng production `8b132752…` làm RC cuối khi chưa fix.
2. Rebuild application ARMv7 musl hard-float release từ **commit đã fix** với cấu
   hình Cortex-A9 hiện có: `cargo zigbuild --locked -p verso --release
   --no-default-features --features verso/kindle --target armv7-unknown-linux-musleabihf`.
   Alias `cargo kindle-build --locked` cũng build helper tools, không bắt buộc khi
   reuse đúng helper đã verify. Kiểm tra ELF static/ABI hiện có. Không coi desktop SHA là ARM identity.
3. Ghi SHA256 mới của executable. Trusted launcher hiện chỉ allow exact historical
   ARM hashes; phải admit hash mới qua bootstrap review, giữ pin/copy/hash, fd9,
   namespace locking và failed-launch/normal-exit recovery. Không lấy hash từ
   filename hoặc installed.json để tự cấp admission.
4. Reuse helper/entry/assets **nếu kiểm tra đúng bytes từ receipt đã có**: mDNS,
   titlebar, SSH build sources, Library scriptlet/KUAL/KPM và fonts không đổi từ
   pre-B1 ([source comparison](evidence/next-candidate.json)); không suy source
   unchanged thành certification cho một binary không rõ nguồn. Launcher assembled
   hiện tại SHA256 `82263f89f9b6405d300d4f94f7fd9f5b518b71679fa1cb637c929c89ba8c1f5f`
   (64,205 bytes), chứa B1.1; thêm admission hash mới sẽ đổi bytes/hash này nữa.
5. Chuẩn bị **offline ZIP mới**, chỉ candidate executable + launcher admission mới
   và manifest/component/archive identities mới, kèm các entry/helpers/resources
   còn thiếu hoặc thực sự đổi. Kiểm kê/seal receipt mới. Không splice vào seal cũ.
   Historical ARM `4d525a19…` và payload cũ không chứa accepted B1–B4.
6. Installation sau owner review: exit/stop readers và xác nhận namespace không có
   writer, backup owned components/manifest, thay đúng owned executable/launcher
   và manifest bằng cơ chế kiểm tra/atomic hiện có. Giữ nguyên data, settings,
   BookState/stats/annotations, documents/added folders, sidecars và stock/KOReader.
   Không clean install/reset, không blind overwrite bootstrap hoặc data; giữ
   rollback đã admission đúng và xác minh quyền executable/data sau copy.

Không ARM build/package/admission mutation/device install, không push/PR/release.
Không có final ZIP mới hay named sealed payload được certify ở checkpoint này.
**Dừng owner review với đúng một blocker Web Books nêu trên.**
