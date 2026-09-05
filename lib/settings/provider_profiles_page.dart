import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_widgets.dart';
import 'package:kevera_next/settings/provider_profile_edit_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/providers.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class ProviderProfilesPage extends StatefulWidget {
  const ProviderProfilesPage({
    super.key,
    required this.core,
    required this.credentialStore,
  });
  final KeveraCore core;
  final ProviderProfileCredentialStore credentialStore;
  @override
  State<ProviderProfilesPage> createState() => _ProviderProfilesPageState();
}

class _ProviderProfilesPageState extends State<ProviderProfilesPage> {
  List<SupplierView> _providers = [];
  List<ModelView> _models = [];
  String _query = '';
  String? _error;
  bool _loading = true, _reordering = false;
  int _epoch = 0;
  @override
  void initState() {
    super.initState();
    _refresh();
  }

  Future<void> _refresh() async {
    final epoch = ++_epoch;
    try {
      final providers = await widget.core.listSuppliers();
      final models = await widget.core.listModels();
      if (!mounted || epoch != _epoch) return;
      setState(() {
        _providers = providers;
        _models = models;
        _error = null;
        _loading = false;
      });
    } catch (error) {
      if (mounted && epoch == _epoch) {
        setState(() {
          _error = providerErrorMessage(error);
          _loading = false;
        });
      }
    }
  }

  Future<void> _edit([SupplierView? provider]) async {
    final created = await Navigator.of(context).push<SupplierView>(
      MaterialPageRoute(
        builder: (_) => ProviderProfileEditPage(
          core: widget.core,
          credentialStore: widget.credentialStore,
          supplier: provider,
        ),
      ),
    );
    if (!mounted) return;
    if (created != null && provider == null) {
      await _open(created);
    } else if (mounted) {
      await _refresh();
    }
  }

  Future<void> _open(SupplierView provider) async {
    await Navigator.of(context).push<void>(
      MaterialPageRoute(
        builder: (_) => ProviderModelsPage(
          core: widget.core,
          credentials: widget.credentialStore,
          provider: provider,
        ),
      ),
    );
    if (mounted) await _refresh();
  }

  Future<void> _reorder(int from, int to) async {
    if (_reordering || _query.isNotEmpty) return;
    final ids = _providers.map((p) => p.id).toList();
    ids.insert(to, ids.removeAt(from));
    setState(() => _reordering = true);
    try {
      await widget.core.reorderSuppliers(ids: ids);
      await _refresh();
    } catch (error) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text(providerErrorMessage(error))));
      }
    } finally {
      if (mounted) setState(() => _reordering = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final query = _query.trim().toLowerCase();
    final visible = _providers
        .where(
          (p) =>
              '${p.config.displayName} ${providerProtocolLabel(p.config.kind)}'
                  .toLowerCase()
                  .contains(query) ||
              _models.any(
                (m) =>
                    m.providerId == p.id &&
                    '${m.config.displayName} ${m.config.model}'
                        .toLowerCase()
                        .contains(query),
              ),
        )
        .toList();
    return Scaffold(
      appBar: KeAppBar(
        title: '供应商',
        actions: [
          IconButton(
            tooltip: '添加供应商',
            onPressed: _reordering ? null : () => _edit(),
            icon: const Icon(Icons.add),
          ),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : _error != null
          ? KeEmptyState(
              icon: Icons.error_outline,
              title: _error!,
              action: KeButton(label: '重试', onPressed: _refresh),
            )
          : _providers.isEmpty
          ? KeEmptyState(
              icon: Icons.hub_outlined,
              title: '连接你的模型供应商',
              message: '添加 API 连接，再获取模型列表或手动添加模型。',
              action: KeButton(label: '添加供应商', onPressed: () => _edit()),
            )
          : Column(
              children: [
                Padding(
                  padding: const EdgeInsets.all(16),
                  child: TextField(
                    decoration: const InputDecoration(
                      hintText: '搜索供应商或模型',
                      prefixIcon: Icon(Icons.search),
                    ),
                    onChanged: (value) => setState(() => _query = value),
                  ),
                ),
                Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 20,
                    vertical: 4,
                  ),
                  child: Align(
                    alignment: Alignment.centerLeft,
                    child: Text(
                      '${_providers.length} 个供应商 · ${_models.length} 个模型',
                    ),
                  ),
                ),
                if (_reordering) const LinearProgressIndicator(),
                Expanded(
                  child: visible.isEmpty
                      ? const KeEmptyState(
                          icon: Icons.search_off,
                          title: '没有匹配的供应商',
                        )
                      : RefreshIndicator(
                          onRefresh: _refresh,
                          child: ReorderableListView.builder(
                            physics: const AlwaysScrollableScrollPhysics(),
                            padding: const EdgeInsets.fromLTRB(16, 8, 16, 24),
                            buildDefaultDragHandles: false,
                            itemCount: visible.length,
                            onReorderItem: _reorder,
                            itemBuilder: (context, index) {
                              final provider = visible[index];
                              final models = _models.where(
                                (m) => m.providerId == provider.id,
                              );
                              final active = models
                                  .where((m) => m.isActive)
                                  .firstOrNull;
                              return KeCard(
                                key: ValueKey(provider.id),
                                margin: const EdgeInsets.only(bottom: 10),
                                padding: EdgeInsets.zero,
                                child: KeListRow(
                                  leading: ProviderAvatar(
                                    kind: provider.config.kind,
                                  ),
                                  title: provider.config.displayName,
                                  titleMaxLines: 2,
                                  subtitle:
                                      '${providerProtocolLabel(provider.config.kind)} · ${models.length} 个模型${active == null ? '' : '\n当前：${active.config.displayName}'}',
                                  subtitleMaxLines: 3,
                                  onTap: _reordering
                                      ? null
                                      : () => _open(provider),
                                  trailing: Row(
                                    mainAxisSize: MainAxisSize.min,
                                    children: [
                                      IconButton(
                                        tooltip: '编辑供应商',
                                        onPressed: _reordering
                                            ? null
                                            : () => _edit(provider),
                                        icon: const Icon(Icons.tune),
                                      ),
                                      if (_query.isEmpty && !_reordering)
                                        ReorderableDragStartListener(
                                          index: index,
                                          child: const SizedBox(
                                            width: 44,
                                            height: 48,
                                            child: Icon(Icons.drag_handle),
                                          ),
                                        ),
                                    ],
                                  ),
                                ),
                              );
                            },
                          ),
                        ),
                ),
              ],
            ),
    );
  }
}

class ProviderModelsPage extends StatefulWidget {
  const ProviderModelsPage({
    super.key,
    required this.core,
    required this.credentials,
    required this.provider,
  });
  final KeveraCore core;
  final ProviderProfileCredentialStore credentials;
  final SupplierView provider;
  @override
  State<ProviderModelsPage> createState() => _ProviderModelsPageState();
}

class _ProviderModelsPageState extends State<ProviderModelsPage> {
  late SupplierView _provider;
  List<ModelView> _models = [];
  bool _selectionMode = false, _favoritesOnly = false, _testing = false;
  final Set<String> _selected = {};
  final Map<String, String> _results = {};
  String _query = '';
  String? _error;
  bool _loading = true;
  bool _busy = false;
  bool _cancelTests = false, _choosingDiscovered = false;
  String? _testId;
  int _epoch = 0;
  String get _target =>
      ProviderProfileCredentialStore.supplierTarget(_provider.config);
  @override
  void initState() {
    super.initState();
    _provider = widget.provider;
    _refresh();
  }

  @override
  void dispose() {
    _cancelTests = true;
    unawaited(_cancelTest());
    _epoch++;
    super.dispose();
  }

  void _report(Object error) {
    if (mounted) {
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(providerErrorMessage(error))));
    }
  }

  Future<void> _refresh() async {
    final epoch = ++_epoch;
    try {
      final models = await widget.core.listModels(providerId: _provider.id);
      if (!mounted || epoch != _epoch) return;
      setState(() {
        _models = models;
        _error = null;
        _loading = false;
        _selected.removeWhere((id) => !models.any((m) => m.id == id));
      });
    } catch (e) {
      if (mounted && epoch == _epoch) {
        setState(() {
          _error = providerErrorMessage(e);
          _loading = false;
        });
      }
    }
  }

  Future<void> _edit([ModelView? model, bool copy = false]) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => ModelEditPage(
          core: widget.core,
          credentials: widget.credentials,
          provider: _provider,
          model: model,
          copy: copy,
        ),
      ),
    );
    if (mounted) await _refresh();
  }

  Future<void> _mutate(Future<void> Function() action) async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      await action();
      if (mounted) await _refresh();
    } catch (error) {
      _report(error);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _editProvider() async {
    await Navigator.of(context).push<SupplierView>(
      MaterialPageRoute(
        builder: (_) => ProviderProfileEditPage(
          core: widget.core,
          credentialStore: widget.credentials,
          supplier: _provider,
        ),
      ),
    );
    if (!mounted) return;
    await _mutate(() async {
      final providers = await widget.core.listSuppliers();
      if (!mounted) return;
      final updated = providers.where((p) => p.id == _provider.id).firstOrNull;
      if (updated == null) {
        Navigator.pop(context);
      } else {
        setState(() => _provider = updated);
      }
    });
  }

  Future<void> _activate(ModelView model) => _mutate(() async {
    final key = await widget.credentials.readApiKey(
      _provider.id,
      target: _target,
    );
    final headers = await widget.credentials.modelHeaders(
      _provider.id,
      model.id,
      _target,
    );
    await widget.core.activateModel(
      id: model.id,
      apiKey: key ?? '',
      headers: headers,
    );
  });

  Future<void> _delete() async {
    final ids = _selected.toList();
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text('删除 ${ids.length} 个模型？'),
        content: const Text('此操作将移除所选模型及其请求头。正在使用的默认模型或任务模型需先更换。'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: const Text('删除'),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;
    await _mutate(() async {
      await widget.core.deleteModels(ids: ids);
      for (final id in ids) {
        await widget.credentials.deleteHeaders('model.$id');
      }
      if (mounted) {
        setState(() {
          _selected.clear();
          _selectionMode = false;
        });
      }
    });
  }

  Future<void> _cancelTest() async {
    _cancelTests = true;
    final id = _testId;
    if (id != null) {
      try {
        await widget.core.cancelModelTest(id: id);
      } catch (e) {
        _report(e);
      }
    }
  }

  Future<void> _test() async {
    final selected = _models.where((m) => _selected.contains(m.id)).toList();
    setState(() {
      _busy = true;
      _testing = true;
      _cancelTests = false;
    });
    try {
      final key = await widget.credentials.readApiKey(
        _provider.id,
        target: _target,
      );
      for (final model in selected) {
        if (_cancelTests || !mounted) break;
        try {
          final headers = await widget.credentials.modelHeaders(
            _provider.id,
            model.id,
            _target,
          );
          if (_cancelTests || !mounted) break;
          setState(() => _results[model.id] = '测试中…');
          _testId = 'batch-$hashCode-${DateTime.now().microsecondsSinceEpoch}';
          final result = await widget.core.testModel(
            testId: _testId,
            provider: _provider.config,
            model: model.config,
            apiKey: key ?? '',
            headers: headers,
          );
          _testId = null;
          if (mounted) {
            setState(() {
              _results[model.id] = result.ok
                  ? '${result.latencyMs} ms'
                  : result.message;
            });
          }
        } catch (e) {
          _testId = null;
          if (mounted) {
            setState(() {
              _results[model.id] = providerErrorMessage(e);
            });
          }
        }
      }
    } catch (e) {
      _report(e);
    } finally {
      if (mounted) {
        setState(() {
          _busy = false;
          _testing = false;
        });
      }
    }
  }

  Future<void> _discover() async {
    setState(() {
      _busy = true;
    });
    try {
      final key = await widget.credentials.readApiKey(
        _provider.id,
        target: _target,
      );
      final models = await widget.core.discoverModels(
        input: _provider.config,
        apiKey: key ?? '',
        headers: ProviderProfileCredentialStore.parseHeaders(
          await widget.credentials.readHeaders(
            'provider.${_provider.id}',
            _target,
          ),
        ),
      );
      if (!mounted) return;
      setState(() => _choosingDiscovered = true);
      final picked = await showDialog<List<DiscoveredModel>>(
        context: context,
        builder: (_) => _DiscoverDialog(
          models: models,
          existing: _models.map((m) => m.config.model).toSet(),
        ),
      );
      if (!mounted) return;
      setState(() => _choosingDiscovered = false);
      if (picked == null) return;
      final added = await widget.core.addDiscoveredModels(
        providerId: _provider.id,
        inputs: picked
            .map(
              (model) => defaultModel(
                _provider.config.kind,
                model.id,
                model.displayName,
              ),
            )
            .toList(),
        headers: ProviderProfileCredentialStore.parseHeaders(
          await widget.credentials.readHeaders(
            'provider.${_provider.id}',
            _target,
          ),
        ),
      );
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('已添加 ${added.length} 个模型')));
      }
    } catch (e) {
      _report(e);
    } finally {
      if (mounted) await _refresh();
      if (mounted) {
        setState(() {
          _busy = false;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final visible = _models
        .where(
          (m) =>
              (!_favoritesOnly || m.config.favorite) &&
              '${m.config.displayName} ${m.config.model}'
                  .toLowerCase()
                  .contains(_query.trim().toLowerCase()),
        )
        .toList();
    final canReorder =
        !_busy && !_selectionMode && _query.isEmpty && !_favoritesOnly;
    final allSelected =
        visible.isNotEmpty && visible.every((m) => _selected.contains(m.id));
    return Scaffold(
      appBar: KeAppBar(
        title: _selectionMode
            ? '已选择 ${_selected.length} 个模型'
            : _provider.config.displayName,
        actions: [
          if (_selectionMode)
            TextButton(
              onPressed: _busy
                  ? null
                  : () => setState(() {
                      _selectionMode = false;
                      _selected.clear();
                    }),
              child: const Text('完成'),
            )
          else ...[
            IconButton(
              tooltip: '供应商设置',
              onPressed: _busy ? null : _editProvider,
              icon: const Icon(Icons.tune),
            ),
            IconButton(
              tooltip: '添加模型',
              onPressed: _busy ? null : () => _edit(),
              icon: const Icon(Icons.add),
            ),
          ],
        ],
      ),
      body: Column(
        children: [
          if (!_selectionMode)
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
              child: KeCard(
                child: Row(
                  children: [
                    ProviderAvatar(kind: _provider.config.kind),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            providerProtocolLabel(_provider.config.kind),
                            style: Theme.of(context).textTheme.titleSmall,
                          ),
                          Text(
                            '${_models.length} 个模型 · ${_models.where((m) => m.config.favorite).length} 个收藏',
                          ),
                        ],
                      ),
                    ),
                    IconButton(
                      tooltip: '获取模型',
                      onPressed: _busy ? null : _discover,
                      icon: const Icon(Icons.cloud_download_outlined),
                    ),
                  ],
                ),
              ),
            ),
          Padding(
            padding: const EdgeInsets.all(16),
            child: TextField(
              decoration: const InputDecoration(
                hintText: '搜索模型名称或 ID',
                prefixIcon: Icon(Icons.search),
              ),
              onChanged: (value) => setState(() => _query = value),
            ),
          ),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16),
            child: Wrap(
              spacing: 8,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                if (!_selectionMode) ...[
                  FilterChip(
                    label: const Text('仅收藏'),
                    selected: _favoritesOnly,
                    onSelected: _busy
                        ? null
                        : (value) => setState(() => _favoritesOnly = value),
                  ),
                  TextButton.icon(
                    onPressed: _busy || _models.isEmpty
                        ? null
                        : () => setState(() => _selectionMode = true),
                    icon: const Icon(Icons.checklist),
                    label: const Text('批量管理'),
                  ),
                ] else ...[
                  TextButton(
                    onPressed: _busy || visible.isEmpty
                        ? null
                        : () => setState(() {
                            if (allSelected) {
                              _selected.removeAll(visible.map((m) => m.id));
                            } else {
                              _selected.addAll(visible.map((m) => m.id));
                            }
                          }),
                    child: Text(allSelected ? '取消全选' : '全选当前结果'),
                  ),
                  TextButton.icon(
                    onPressed: _busy || _selected.isEmpty ? null : _test,
                    icon: const Icon(Icons.network_check),
                    label: const Text('测试'),
                  ),
                  TextButton.icon(
                    onPressed: _busy || _selected.isEmpty ? null : _delete,
                    icon: const Icon(Icons.delete_outline),
                    label: const Text('删除'),
                  ),
                ],
                if (_testing)
                  TextButton(onPressed: _cancelTest, child: const Text('取消测试')),
              ],
            ),
          ),
          if (_busy && !_choosingDiscovered) const LinearProgressIndicator(),
          Expanded(
            child: _loading
                ? const Center(child: CircularProgressIndicator())
                : _error != null
                ? KeEmptyState(
                    icon: Icons.error_outline,
                    title: _error!,
                    action: KeButton(label: '重试', onPressed: _refresh),
                  )
                : visible.isEmpty
                ? KeEmptyState(
                    icon: _models.isEmpty
                        ? Icons.smart_toy_outlined
                        : Icons.search_off,
                    title: _models.isEmpty ? '还没有模型' : '没有匹配的模型',
                    message: _models.isEmpty
                        ? '从供应商获取模型列表，或手动添加模型 ID。'
                        : '试试其他关键词或取消收藏筛选。',
                    action: _models.isEmpty
                        ? KeButton(
                            label: '获取模型',
                            onPressed: _busy ? null : _discover,
                          )
                        : null,
                  )
                : ReorderableListView.builder(
                    padding: const EdgeInsets.fromLTRB(16, 8, 16, 24),
                    buildDefaultDragHandles: false,
                    itemCount: visible.length,
                    onReorderItem: (from, to) async {
                      if (!canReorder) return;
                      final ids = _models.map((m) => m.id).toList();
                      ids.insert(to, ids.removeAt(from));
                      await _mutate(
                        () => widget.core.reorderModels(
                          providerId: _provider.id,
                          ids: ids,
                        ),
                      );
                    },
                    itemBuilder: (context, index) {
                      final model = visible[index];
                      final capabilities = [
                        if (model.config.vision == true) '图像',
                        if (model.config.tools == true) '工具',
                        if (model.config.reasoning == true) '推理',
                      ];
                      return KeCard(
                        key: ValueKey(model.id),
                        margin: const EdgeInsets.only(bottom: 8),
                        padding: EdgeInsets.zero,
                        child: Material(
                          type: MaterialType.transparency,
                          child: ListTile(
                            contentPadding: const EdgeInsets.symmetric(
                              horizontal: 12,
                              vertical: 6,
                            ),
                            leading: _selectionMode
                                ? Checkbox(
                                    value: _selected.contains(model.id),
                                    onChanged: _busy
                                        ? null
                                        : (value) => setState(() {
                                            if (value == true) {
                                              _selected.add(model.id);
                                            } else {
                                              _selected.remove(model.id);
                                            }
                                          }),
                                  )
                                : IconButton(
                                    tooltip: model.config.favorite
                                        ? '取消收藏'
                                        : '收藏模型',
                                    icon: Icon(
                                      model.config.favorite
                                          ? Icons.star
                                          : Icons.star_border,
                                    ),
                                    onPressed: _busy
                                        ? null
                                        : () => _mutate(
                                            () => widget.core.setModelFavorite(
                                              id: model.id,
                                              favorite: !model.config.favorite,
                                            ),
                                          ),
                                  ),
                            title: Text(
                              model.config.displayName,
                              maxLines: 2,
                              overflow: TextOverflow.ellipsis,
                            ),
                            subtitle: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  model.config.model,
                                  maxLines: 2,
                                  overflow: TextOverflow.ellipsis,
                                ),
                                Text(
                                  providerProtocolLabel(model.config.protocol),
                                  style: Theme.of(context).textTheme.labelSmall,
                                ),
                                if (model.isActive)
                                  Text(
                                    '当前默认模型',
                                    style: TextStyle(
                                      color: Theme.of(context)
                                          .colorScheme
                                          .primary,
                                      fontWeight: FontWeight.w600,
                                    ),
                                  ),
                                if (capabilities.isNotEmpty)
                                  Text(
                                    capabilities.join(' · '),
                                    style: Theme.of(context)
                                        .textTheme
                                        .labelSmall,
                                  ),
                                if (_results[model.id] case final result?)
                                  Text(result),
                              ],
                            ),
                            onLongPress: _busy
                                ? null
                                : () => setState(() {
                                    _selectionMode = true;
                                    _selected.add(model.id);
                                  }),
                            onTap: _busy
                                ? null
                                : () {
                                    if (_selectionMode) {
                                      setState(() {
                                        if (!_selected.add(model.id)) {
                                          _selected.remove(model.id);
                                        }
                                      });
                                    } else {
                                      _edit(model);
                                    }
                                  },
                            trailing: _selectionMode
                                ? null
                                : Row(
                                    mainAxisSize: MainAxisSize.min,
                                    children: [
                                      PopupMenuButton<String>(
                                        enabled: !_busy,
                                        tooltip: '模型操作',
                                        onSelected: (value) {
                                          switch (value) {
                                            case 'activate':
                                              _activate(model);
                                            case 'clear':
                                              _mutate(
                                                widget.core.clearActiveProvider,
                                              );
                                            case 'copy':
                                              _edit(model, true);
                                            case 'edit':
                                              _edit(model);
                                          }
                                        },
                                        itemBuilder: (_) => [
                                          PopupMenuItem(
                                            value: model.isActive
                                                ? 'clear'
                                                : 'activate',
                                            child: Text(
                                              model.isActive
                                                  ? '取消默认模型'
                                                  : '设为默认模型',
                                            ),
                                          ),
                                          const PopupMenuItem(
                                            value: 'edit',
                                            child: Text('编辑模型'),
                                          ),
                                          const PopupMenuItem(
                                            value: 'copy',
                                            child: Text('复制模型'),
                                          ),
                                        ],
                                      ),
                                      if (canReorder)
                                        ReorderableDragStartListener(
                                          index: index,
                                          child: const SizedBox(
                                            width: 44,
                                            height: 48,
                                            child: Icon(Icons.drag_handle),
                                          ),
                                        ),
                                    ],
                                  ),
                          ),
                        ),
                      );
                    },
                  ),
          ),
        ],
      ),
    );
  }
}

class _DiscoverDialog extends StatefulWidget {
  const _DiscoverDialog({required this.models, required this.existing});
  final List<DiscoveredModel> models;
  final Set<String> existing;
  @override
  State<_DiscoverDialog> createState() => _DiscoverDialogState();
}

class _DiscoverDialogState extends State<_DiscoverDialog> {
  final Set<String> _selected = {};
  String _query = '';
  @override
  Widget build(BuildContext context) {
    final visible = widget.models
        .where(
          (m) => '${m.id} ${m.displayName}'.toLowerCase().contains(
            _query.trim().toLowerCase(),
          ),
        )
        .toList();
    final available = visible.where((m) => !widget.existing.contains(m.id));
    final allSelected =
        available.isNotEmpty &&
        available.every((m) => _selected.contains(m.id));
    return AlertDialog(
      title: const Text('添加模型'),
      content: SizedBox(
        width: 440,
        height: MediaQuery.sizeOf(context).height * .5,
        child: Column(
          children: [
            TextField(
              decoration: const InputDecoration(
                hintText: '搜索模型',
                prefixIcon: Icon(Icons.search),
              ),
              onChanged: (value) => setState(() => _query = value),
            ),
            Row(
              children: [
                Expanded(child: Text('已选择 ${_selected.length} 个')),
                TextButton(
                  onPressed: available.isEmpty
                      ? null
                      : () => setState(() {
                          if (allSelected) {
                            _selected.removeAll(available.map((m) => m.id));
                          } else {
                            _selected.addAll(available.map((m) => m.id));
                          }
                        }),
                  child: Text(allSelected ? '取消全选' : '全选当前结果'),
                ),
              ],
            ),
            Expanded(
              child: visible.isEmpty
                  ? const Center(child: Text('没有匹配的模型'))
                  : ListView.builder(
                      itemCount: visible.length,
                      itemBuilder: (context, index) {
                        final model = visible[index];
                        final exists = widget.existing.contains(model.id);
                        return CheckboxListTile(
                          contentPadding: EdgeInsets.zero,
                          title: Text(model.displayName),
                          subtitle: Text(
                            '${model.id}${exists ? ' · 已添加' : ''}',
                          ),
                          value: exists || _selected.contains(model.id),
                          onChanged: exists
                              ? null
                              : (value) => setState(() {
                                  if (value == true) {
                                    _selected.add(model.id);
                                  } else {
                                    _selected.remove(model.id);
                                  }
                                }),
                        );
                      },
                    ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('取消'),
        ),
        TextButton(
          onPressed: _selected.isEmpty
              ? null
              : () => Navigator.pop(
                  context,
                  widget.models.where((m) => _selected.contains(m.id)).toList(),
                ),
          child: const Text('添加所选'),
        ),
      ],
    );
  }
}
