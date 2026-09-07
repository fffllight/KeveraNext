import 'package:flutter/cupertino.dart';

import '../../theme/tokens/ke_tokens.dart';

class KeActivityIndicator extends StatelessWidget {
  const KeActivityIndicator({super.key, this.color});
  final Color? color;

  @override
  Widget build(BuildContext context) => SizedBox.square(
    dimension: 20,
    child: FittedBox(
      fit: BoxFit.scaleDown,
      child: CupertinoActivityIndicator(
        color: color ?? context.keTokens.colors.textSecondary,
      ),
    ),
  );
}
