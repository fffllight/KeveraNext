import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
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
  String? _error;
  bool _loading = true;
  int _epoch = 0;
  @override
  void initState() {
    super.initState();
    _refresh();
  }

  Future<void> _refresh() async {
    if (!mounted) return;
    final epoch = ++_epoch;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final providers = await widget.core.listSuppliers();
      if (mounted && epoch == _epoch) {
        setState(() {
          _providers = providers;
        });
      }
    } catch (_) {
      if (mounted && epoch == _epoch) {
        setState(() {
          _error = 'Could not load provider profiles.';
        });
      }
    } finally {
      if (mounted && epoch == _epoch) {
        setState(() {
          _loading = false;
        });
      }
    }
  }

  Future<void> _edit([SupplierView? provider]) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => ProviderProfileEditPage(
          core: widget.core,
          credentialStore: widget.credentialStore,
          supplier: provider,
        ),
      ),
    );
    if (mounted) await _refresh();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: KeAppBar(
      title: 'Providers',
      actions: [
        IconButton(
          tooltip: 'Add Provider',
          onPressed: () => _edit(),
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
            action: KeButton(label: 'Retry', onPressed: _refresh),
          )
        : _providers.isEmpty
        ? KeEmptyState(
            icon: Icons.cloud_outlined,
            title: 'No providers configured',
            message: 'Add a provider, then select or add its models.',
            action: KeButton(label: 'Add provider', onPressed: () => _edit()),
          )
        : ListView(
            children: [
              KeListGroup(
                header: 'Providers',
                children: [
                  for (final provider in _providers)
                    KeListRow(
                      title: provider.config.displayName,
                      subtitle: provider.config.kind,
                      trailing: IconButton(
                        tooltip: 'Edit provider',
                        icon: const Icon(Icons.edit_outlined),
                        onPressed: () => _edit(provider),
                      ),
                      onTap: () async {
                        await Navigator.of(context).push(
                          MaterialPageRoute<void>(
                            builder: (_) => ProviderModelsPage(
                              core: widget.core,
                              credentials: widget.credentialStore,
                              provider: provider,
                            ),
                          ),
                        );
                        if (mounted) await _refresh();
                      },
                    ),
                ],
              ),
            ],
          ),
  );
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
  List<ModelView> _models = [];
  final Set<String> _selected = {};
  final Map<String, String> _results = {};
  String _query = '';
  String? _error;
  bool _loading = true;
  bool _busy = false;
  bool _cancelTests = false;
  String? _testId;
  int _epoch = 0;
  String get _target =>
      ProviderProfileCredentialStore.supplierTarget(widget.provider.config);
  @override
  void initState() {
    super.initState();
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
          .showSnackBar(SnackBar(content: Text('$error')));
    }
  }

  Future<void> _refresh() async {
    final epoch = ++_epoch;
    try {
      final models = await widget.core.listModels(
        providerId: widget.provider.id,
      );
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
          _error = '$e';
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
          provider: widget.provider,
          model: model,
          copy: copy,
        ),
      ),
    );
    if (mounted) await _refresh();
  }

  Future<void> _activate(ModelView model) async {
    try {
      final key = await widget.credentials.readApiKey(
        widget.provider.id,
        target: _target,
      );
      await widget.core.activateModel(
        id: model.id,
        apiKey: key ?? '',
        headers: await widget.credentials.modelHeaders(
          widget.provider.id,
          model.id,
          _target,
        ),
      );
      await _refresh();
    } catch (e) {
      _report(e);
    }
  }

  Future<void> _delete() async {
    final ids = _selected.toList();
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text('Delete ${ids.length} models?'),
        content: const Text('Provider credentials will be kept.'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('Cancel'),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: const Text('Delete'),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;
    try {
      await widget.core.deleteModels(ids: ids);
      for (final id in ids) {
        await widget.credentials.deleteHeaders('model.$id');
      }
      await _refresh();
    } catch (e) {
      _report(e);
    }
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
      _cancelTests = false;
    });
    try {
      final key = await widget.credentials.readApiKey(
        widget.provider.id,
        target: _target,
      );
      for (final model in selected) {
        if (_cancelTests || !mounted) break;
        setState(() {
          _results[model.id] = 'Testing…';
        });
        try {
          final headers = await widget.credentials.modelHeaders(
            widget.provider.id,
            model.id,
            _target,
          );
          if (_cancelTests || !mounted) break;
          _testId = 'batch-$hashCode-${DateTime.now().microsecondsSinceEpoch}';
          final result = await widget.core.testModel(
            testId: _testId,
            provider: widget.provider.config,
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
              _results[model.id] = '$e';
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
        widget.provider.id,
        target: _target,
      );
      final models = await widget.core.discoverModels(
        input: widget.provider.config,
        apiKey: key ?? '',
        headers: ProviderProfileCredentialStore.parseHeaders(
          await widget.credentials.readHeaders(
            'provider.${widget.provider.id}',
            _target,
          ),
        ),
      );
      if (!mounted) return;
      setState(() {
        _busy = false;
      });
      final picked = await showDialog<List<DiscoveredModel>>(
        context: context,
        builder: (_) => _DiscoverDialog(
          models: models,
          existing: _models.map((m) => m.config.model).toSet(),
        ),
      );
      if (picked == null || !mounted) return;
      setState(() {
        _busy = true;
      });
      for (final model in picked) {
        await widget.core.saveModel(
          providerId: widget.provider.id,
          input: defaultModel(
            widget.provider.config.kind,
            model.id,
            model.displayName,
          ),
          headers: const [],
        );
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
          (m) => '${m.config.displayName} ${m.config.model}'
              .toLowerCase()
              .contains(_query.toLowerCase()),
        )
        .toList();
    return Scaffold(
      appBar: KeAppBar(
        title: widget.provider.config.displayName,
        actions: [
          IconButton(
            tooltip: 'Fetch models',
            onPressed: _busy ? null : _discover,
            icon: const Icon(Icons.cloud_download_outlined),
          ),
          IconButton(
            tooltip: 'Add model',
            onPressed: _busy ? null : () => _edit(),
            icon: const Icon(Icons.add),
          ),
        ],
      ),
      body: Column(
        children: [
          Padding(
            padding: const EdgeInsets.all(16),
            child: TextField(
              decoration: const InputDecoration(
                labelText: 'Search models',
                prefixIcon: Icon(Icons.search),
              ),
              onChanged: (value) => setState(() {
                _query = value;
              }),
            ),
          ),
          Wrap(
            spacing: 8,
            children: [
              TextButton(
                onPressed: _busy
                    ? null
                    : () => setState(() {
                        _selected
                          ..clear()
                          ..addAll(visible.map((m) => m.id));
                      }),
                child: const Text('Select all'),
              ),
              TextButton(
                onPressed: _busy || _selected.isEmpty ? null : _test,
                child: const Text('Test selected'),
              ),
              TextButton(
                onPressed: _busy || _selected.isEmpty ? null : _delete,
                child: const Text('Delete selected'),
              ),
              if (_busy)
                TextButton(
                  onPressed: _cancelTest,
                  child: const Text('Cancel tests'),
                ),
              TextButton(
                onPressed: _busy
                    ? null
                    : () async {
                        try {
                          await widget.core.clearActiveProvider();
                          await _refresh();
                        } catch (e) {
                          _report(e);
                        }
                      },
                child: const Text('Clear current model'),
              ),
            ],
          ),
          if (_busy) const LinearProgressIndicator(),
          Expanded(
            child: _loading
                ? const Center(child: CircularProgressIndicator())
                : _error != null
                ? KeEmptyState(
                    icon: Icons.error_outline,
                    title: _error!,
                    action: KeButton(label: 'Retry', onPressed: _refresh),
                  )
                : visible.isEmpty
                ? const KeEmptyState(
                    icon: Icons.smart_toy_outlined,
                    title: 'No models',
                    message: 'Fetch models or add a model manually.',
                  )
                : ReorderableListView.builder(
                    itemCount: visible.length,
                    onReorderItem: (oldIndex, newIndex) async {
                      if (_busy || _query.isNotEmpty) return;
                      final ids = _models.map((m) => m.id).toList();
                      ids.insert(newIndex, ids.removeAt(oldIndex));
                      setState(() {
                        _busy = true;
                      });
                      try {
                        await widget.core.reorderModels(
                          providerId: widget.provider.id,
                          ids: ids,
                        );
                        await _refresh();
                      } catch (e) {
                        _report(e);
                      } finally {
                        if (mounted) {
                          setState(() {
                            _busy = false;
                          });
                        }
                      }
                    },
                    itemBuilder: (context, index) {
                      final model = visible[index];
                      return ListTile(
                        key: ValueKey(model.id),
                        leading: Checkbox(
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
                        ),
                        title: Text(
                          '${model.isActive ? '✓ ' : ''}${model.config.displayName}',
                        ),
                        subtitle: Text(
                          '${model.config.model}\n${_results[model.id] ?? model.config.protocol}',
                        ),
                        onTap: _busy ? null : () => _activate(model),
                        trailing: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            IconButton(
                              tooltip: 'Favorite',
                              icon: Icon(
                                model.config.favorite
                                    ? Icons.star
                                    : Icons.star_border,
                              ),
                              onPressed: () async {
                                try {
                                  await widget.core.setModelFavorite(
                                    id: model.id,
                                    favorite: !model.config.favorite,
                                  );
                                  await _refresh();
                                } catch (e) {
                                  _report(e);
                                }
                              },
                            ),
                            PopupMenuButton<String>(
                              enabled: !_busy,
                              onSelected: (value) =>
                                  _edit(model, value == 'copy'),
                              itemBuilder: (_) => [
                                const PopupMenuItem(
                                  value: 'edit',
                                  child: Text('Edit'),
                                ),
                                const PopupMenuItem(
                                  value: 'copy',
                                  child: Text('Duplicate'),
                                ),
                              ],
                            ),
                          ],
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
  Widget build(BuildContext context) => AlertDialog(
    title: const Text('Add models'),
    content: SizedBox(
      width: 440,
      height: 420,
      child: Column(
        children: [
          TextField(
            decoration: const InputDecoration(labelText: 'Search'),
            onChanged: (value) => setState(() {
              _query = value;
            }),
          ),
          Expanded(
            child: ListView(
              children: [
                for (final model in widget.models.where(
                  (m) => '${m.id} ${m.displayName}'.toLowerCase().contains(
                    _query.toLowerCase(),
                  ),
                ))
                  CheckboxListTile(
                    title: Text(model.displayName),
                    subtitle: Text(model.id),
                    value:
                        widget.existing.contains(model.id) ||
                        _selected.contains(model.id),
                    onChanged: widget.existing.contains(model.id)
                        ? null
                        : (value) => setState(() {
                            if (value == true) {
                              _selected.add(model.id);
                            } else {
                              _selected.remove(model.id);
                            }
                          }),
                  ),
              ],
            ),
          ),
        ],
      ),
    ),
    actions: [
      TextButton(
        onPressed: () => Navigator.pop(context),
        child: const Text('Cancel'),
      ),
      TextButton(
        onPressed: () => Navigator.pop(
          context,
          widget.models.where((m) => _selected.contains(m.id)).toList(),
        ),
        child: const Text('Add selected'),
      ),
    ],
  );
}
