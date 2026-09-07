import 'package:flutter/material.dart';

import '../../theme/tokens/ke_tokens.dart';
import 'ke_list_row.dart';

class KeDisclosure extends StatefulWidget {
  const KeDisclosure({
    super.key,
    required this.title,
    required this.children,
    this.subtitle,
    this.initiallyExpanded = false,
    this.maintainState = false,
    this.childrenPadding = EdgeInsets.zero,
  });
  final Widget title;
  final Widget? subtitle;
  final List<Widget> children;
  final bool initiallyExpanded, maintainState;
  final EdgeInsetsGeometry childrenPadding;

  @override
  State<KeDisclosure> createState() => _KeDisclosureState();
}

class _KeDisclosureState extends State<KeDisclosure> {
  final _controller = ExpansibleController();

  @override
  void initState() {
    super.initState();
    if (widget.initiallyExpanded) _controller.expand();
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Expansible(
    controller: _controller,
    maintainState: widget.maintainState,
    headerBuilder: (context, animation) => Semantics(
      expanded: _controller.isExpanded,
      child: KeListRow(
        titleWidget: widget.title,
        subtitleWidget: widget.subtitle,
        onTap: _controller.toggle,
        trailing: RotationTransition(
          turns: animation.drive(Tween(begin: 0.0, end: 0.5)),
          child: Icon(
            Icons.expand_more,
            color: context.keTokens.colors.textSecondary,
          ),
        ),
      ),
    ),
    bodyBuilder: (context, animation) => Padding(
      padding: widget.childrenPadding,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: widget.children,
      ),
    ),
  );
}
