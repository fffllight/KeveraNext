import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/swipe_variant_info.dart';

void main() {
  test(
    'navigation skips failed variants and preserves the current failed slot',
    () {
      SwipeVariantInfo info(int index) => SwipeVariantInfo(
        index: index,
        variantIds: const ['v1', 'v2', 'v3'],
        selectableIds: const {'v1', 'v3'},
      );
      expect(info(2).previous, 'v1');
      expect(info(0).next, 'v3');
      expect(info(1).previous, 'v1');
      expect(info(1).next, 'v3');
      expect(info(1).count, 3);
    },
  );
}
