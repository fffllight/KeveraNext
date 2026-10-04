// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint, type=warning, deprecated_member_use, deprecated_member_use_from_same_package
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'generation.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// GENERATED CODE - DO NOT MODIFY BY HAND
// dart format off
T _$identity<T>(T value) => value;
/// @nodoc
mixin _$GenerationEvent {

 String get generationId;
/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GenerationEventCopyWith<GenerationEvent> get copyWith => _$GenerationEventCopyWithImpl<GenerationEvent>(this as GenerationEvent, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as GenerationEvent;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is GenerationEvent&&(identical(other.generationId, _this.generationId) || other.generationId == _this.generationId));
}


@override
int get hashCode {
  final _this = this as GenerationEvent;
  return Object.hash(runtimeType,_this.generationId);
}

@override
String toString() {
  final _this = this as GenerationEvent;
  return 'GenerationEvent(generationId: ${_this.generationId})';
}


}

/// @nodoc
abstract mixin class $GenerationEventCopyWith<$Res>  {
  factory $GenerationEventCopyWith(GenerationEvent value, $Res Function(GenerationEvent) _then) = _$GenerationEventCopyWithImpl;
@useResult
$Res call({
 String generationId
});




}
/// @nodoc
class _$GenerationEventCopyWithImpl<$Res>
    implements $GenerationEventCopyWith<$Res> {
  _$GenerationEventCopyWithImpl(this._self, this._then);

  final GenerationEvent _self;
  final $Res Function(GenerationEvent) _then;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? generationId = null,}) {
  return _then(_self.copyWith(
generationId: null == generationId ? _self.generationId : generationId // ignore: cast_nullable_to_non_nullable
as String,
  ));
}

}


/// Adds pattern-matching-related methods to [GenerationEvent].
extension GenerationEventPatterns on GenerationEvent {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( GenerationEvent_ContextSummaryFailed value)?  contextSummaryFailed,TResult Function( GenerationEvent_Started value)?  started,TResult Function( GenerationEvent_TextDelta value)?  textDelta,TResult Function( GenerationEvent_ReasoningDelta value)?  reasoningDelta,TResult Function( GenerationEvent_UsageUpdated value)?  usageUpdated,TResult Function( GenerationEvent_ToolStateUpdated value)?  toolStateUpdated,TResult Function( GenerationEvent_Completed value)?  completed,TResult Function( GenerationEvent_Cancelled value)?  cancelled,TResult Function( GenerationEvent_Failed value)?  failed,required TResult orElse(),}){
final _that = this;
switch (_that) {
case GenerationEvent_ContextSummaryFailed() when contextSummaryFailed != null:
return contextSummaryFailed(_that);case GenerationEvent_Started() when started != null:
return started(_that);case GenerationEvent_TextDelta() when textDelta != null:
return textDelta(_that);case GenerationEvent_ReasoningDelta() when reasoningDelta != null:
return reasoningDelta(_that);case GenerationEvent_UsageUpdated() when usageUpdated != null:
return usageUpdated(_that);case GenerationEvent_ToolStateUpdated() when toolStateUpdated != null:
return toolStateUpdated(_that);case GenerationEvent_Completed() when completed != null:
return completed(_that);case GenerationEvent_Cancelled() when cancelled != null:
return cancelled(_that);case GenerationEvent_Failed() when failed != null:
return failed(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( GenerationEvent_ContextSummaryFailed value)  contextSummaryFailed,required TResult Function( GenerationEvent_Started value)  started,required TResult Function( GenerationEvent_TextDelta value)  textDelta,required TResult Function( GenerationEvent_ReasoningDelta value)  reasoningDelta,required TResult Function( GenerationEvent_UsageUpdated value)  usageUpdated,required TResult Function( GenerationEvent_ToolStateUpdated value)  toolStateUpdated,required TResult Function( GenerationEvent_Completed value)  completed,required TResult Function( GenerationEvent_Cancelled value)  cancelled,required TResult Function( GenerationEvent_Failed value)  failed,}){
final _that = this;
switch (_that) {
case GenerationEvent_ContextSummaryFailed():
return contextSummaryFailed(_that);case GenerationEvent_Started():
return started(_that);case GenerationEvent_TextDelta():
return textDelta(_that);case GenerationEvent_ReasoningDelta():
return reasoningDelta(_that);case GenerationEvent_UsageUpdated():
return usageUpdated(_that);case GenerationEvent_ToolStateUpdated():
return toolStateUpdated(_that);case GenerationEvent_Completed():
return completed(_that);case GenerationEvent_Cancelled():
return cancelled(_that);case GenerationEvent_Failed():
return failed(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( GenerationEvent_ContextSummaryFailed value)?  contextSummaryFailed,TResult? Function( GenerationEvent_Started value)?  started,TResult? Function( GenerationEvent_TextDelta value)?  textDelta,TResult? Function( GenerationEvent_ReasoningDelta value)?  reasoningDelta,TResult? Function( GenerationEvent_UsageUpdated value)?  usageUpdated,TResult? Function( GenerationEvent_ToolStateUpdated value)?  toolStateUpdated,TResult? Function( GenerationEvent_Completed value)?  completed,TResult? Function( GenerationEvent_Cancelled value)?  cancelled,TResult? Function( GenerationEvent_Failed value)?  failed,}){
final _that = this;
switch (_that) {
case GenerationEvent_ContextSummaryFailed() when contextSummaryFailed != null:
return contextSummaryFailed(_that);case GenerationEvent_Started() when started != null:
return started(_that);case GenerationEvent_TextDelta() when textDelta != null:
return textDelta(_that);case GenerationEvent_ReasoningDelta() when reasoningDelta != null:
return reasoningDelta(_that);case GenerationEvent_UsageUpdated() when usageUpdated != null:
return usageUpdated(_that);case GenerationEvent_ToolStateUpdated() when toolStateUpdated != null:
return toolStateUpdated(_that);case GenerationEvent_Completed() when completed != null:
return completed(_that);case GenerationEvent_Cancelled() when cancelled != null:
return cancelled(_that);case GenerationEvent_Failed() when failed != null:
return failed(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( String generationId,  CoreError error)?  contextSummaryFailed,TResult Function( String generationId,  String assistantMessageId)?  started,TResult Function( String generationId,  String assistantMessageId,  String delta)?  textDelta,TResult Function( String generationId,  String assistantMessageId,  String delta)?  reasoningDelta,TResult Function( String generationId,  BigInt? inputTokens,  BigInt? outputTokens,  BigInt? totalTokens)?  usageUpdated,TResult Function( String generationId,  String toolRunId,  String toolName,  ToolStateView status)?  toolStateUpdated,TResult Function( String generationId,  String assistantMessageId)?  completed,TResult Function( String generationId,  String assistantMessageId)?  cancelled,TResult Function( String generationId,  String assistantMessageId,  CoreError error,  bool terminalPersisted)?  failed,required TResult orElse(),}) {final _that = this;
switch (_that) {
case GenerationEvent_ContextSummaryFailed() when contextSummaryFailed != null:
return contextSummaryFailed(_that.generationId,_that.error);case GenerationEvent_Started() when started != null:
return started(_that.generationId,_that.assistantMessageId);case GenerationEvent_TextDelta() when textDelta != null:
return textDelta(_that.generationId,_that.assistantMessageId,_that.delta);case GenerationEvent_ReasoningDelta() when reasoningDelta != null:
return reasoningDelta(_that.generationId,_that.assistantMessageId,_that.delta);case GenerationEvent_UsageUpdated() when usageUpdated != null:
return usageUpdated(_that.generationId,_that.inputTokens,_that.outputTokens,_that.totalTokens);case GenerationEvent_ToolStateUpdated() when toolStateUpdated != null:
return toolStateUpdated(_that.generationId,_that.toolRunId,_that.toolName,_that.status);case GenerationEvent_Completed() when completed != null:
return completed(_that.generationId,_that.assistantMessageId);case GenerationEvent_Cancelled() when cancelled != null:
return cancelled(_that.generationId,_that.assistantMessageId);case GenerationEvent_Failed() when failed != null:
return failed(_that.generationId,_that.assistantMessageId,_that.error,_that.terminalPersisted);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( String generationId,  CoreError error)  contextSummaryFailed,required TResult Function( String generationId,  String assistantMessageId)  started,required TResult Function( String generationId,  String assistantMessageId,  String delta)  textDelta,required TResult Function( String generationId,  String assistantMessageId,  String delta)  reasoningDelta,required TResult Function( String generationId,  BigInt? inputTokens,  BigInt? outputTokens,  BigInt? totalTokens)  usageUpdated,required TResult Function( String generationId,  String toolRunId,  String toolName,  ToolStateView status)  toolStateUpdated,required TResult Function( String generationId,  String assistantMessageId)  completed,required TResult Function( String generationId,  String assistantMessageId)  cancelled,required TResult Function( String generationId,  String assistantMessageId,  CoreError error,  bool terminalPersisted)  failed,}) {final _that = this;
switch (_that) {
case GenerationEvent_ContextSummaryFailed():
return contextSummaryFailed(_that.generationId,_that.error);case GenerationEvent_Started():
return started(_that.generationId,_that.assistantMessageId);case GenerationEvent_TextDelta():
return textDelta(_that.generationId,_that.assistantMessageId,_that.delta);case GenerationEvent_ReasoningDelta():
return reasoningDelta(_that.generationId,_that.assistantMessageId,_that.delta);case GenerationEvent_UsageUpdated():
return usageUpdated(_that.generationId,_that.inputTokens,_that.outputTokens,_that.totalTokens);case GenerationEvent_ToolStateUpdated():
return toolStateUpdated(_that.generationId,_that.toolRunId,_that.toolName,_that.status);case GenerationEvent_Completed():
return completed(_that.generationId,_that.assistantMessageId);case GenerationEvent_Cancelled():
return cancelled(_that.generationId,_that.assistantMessageId);case GenerationEvent_Failed():
return failed(_that.generationId,_that.assistantMessageId,_that.error,_that.terminalPersisted);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( String generationId,  CoreError error)?  contextSummaryFailed,TResult? Function( String generationId,  String assistantMessageId)?  started,TResult? Function( String generationId,  String assistantMessageId,  String delta)?  textDelta,TResult? Function( String generationId,  String assistantMessageId,  String delta)?  reasoningDelta,TResult? Function( String generationId,  BigInt? inputTokens,  BigInt? outputTokens,  BigInt? totalTokens)?  usageUpdated,TResult? Function( String generationId,  String toolRunId,  String toolName,  ToolStateView status)?  toolStateUpdated,TResult? Function( String generationId,  String assistantMessageId)?  completed,TResult? Function( String generationId,  String assistantMessageId)?  cancelled,TResult? Function( String generationId,  String assistantMessageId,  CoreError error,  bool terminalPersisted)?  failed,}) {final _that = this;
switch (_that) {
case GenerationEvent_ContextSummaryFailed() when contextSummaryFailed != null:
return contextSummaryFailed(_that.generationId,_that.error);case GenerationEvent_Started() when started != null:
return started(_that.generationId,_that.assistantMessageId);case GenerationEvent_TextDelta() when textDelta != null:
return textDelta(_that.generationId,_that.assistantMessageId,_that.delta);case GenerationEvent_ReasoningDelta() when reasoningDelta != null:
return reasoningDelta(_that.generationId,_that.assistantMessageId,_that.delta);case GenerationEvent_UsageUpdated() when usageUpdated != null:
return usageUpdated(_that.generationId,_that.inputTokens,_that.outputTokens,_that.totalTokens);case GenerationEvent_ToolStateUpdated() when toolStateUpdated != null:
return toolStateUpdated(_that.generationId,_that.toolRunId,_that.toolName,_that.status);case GenerationEvent_Completed() when completed != null:
return completed(_that.generationId,_that.assistantMessageId);case GenerationEvent_Cancelled() when cancelled != null:
return cancelled(_that.generationId,_that.assistantMessageId);case GenerationEvent_Failed() when failed != null:
return failed(_that.generationId,_that.assistantMessageId,_that.error,_that.terminalPersisted);case _:
  return null;

}
}

}

/// @nodoc


class GenerationEvent_ContextSummaryFailed extends GenerationEvent {
  const GenerationEvent_ContextSummaryFailed({required this.generationId, required this.error}): super._();
  

@override final  String generationId;
 final  CoreError error;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GenerationEvent_ContextSummaryFailedCopyWith<GenerationEvent_ContextSummaryFailed> get copyWith => _$GenerationEvent_ContextSummaryFailedCopyWithImpl<GenerationEvent_ContextSummaryFailed>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is GenerationEvent_ContextSummaryFailed&&(identical(other.generationId, generationId) || other.generationId == generationId)&&(identical(other.error, error) || other.error == error));
}


@override
int get hashCode {
    return Object.hash(runtimeType,generationId,error);
}

@override
String toString() {
    return 'GenerationEvent.contextSummaryFailed(generationId: $generationId, error: $error)';
}


}

/// @nodoc
abstract mixin class $GenerationEvent_ContextSummaryFailedCopyWith<$Res> implements $GenerationEventCopyWith<$Res> {
  factory $GenerationEvent_ContextSummaryFailedCopyWith(GenerationEvent_ContextSummaryFailed value, $Res Function(GenerationEvent_ContextSummaryFailed) _then) = _$GenerationEvent_ContextSummaryFailedCopyWithImpl;
@override @useResult
$Res call({
 String generationId, CoreError error
});




}
/// @nodoc
class _$GenerationEvent_ContextSummaryFailedCopyWithImpl<$Res>
    implements $GenerationEvent_ContextSummaryFailedCopyWith<$Res> {
  _$GenerationEvent_ContextSummaryFailedCopyWithImpl(this._self, this._then);

  final GenerationEvent_ContextSummaryFailed _self;
  final $Res Function(GenerationEvent_ContextSummaryFailed) _then;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? generationId = null,Object? error = null,}) {
  return _then(GenerationEvent_ContextSummaryFailed(
generationId: null == generationId ? _self.generationId : generationId // ignore: cast_nullable_to_non_nullable
as String,error: null == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as CoreError,
  ));
}


}

/// @nodoc


class GenerationEvent_Started extends GenerationEvent {
  const GenerationEvent_Started({required this.generationId, required this.assistantMessageId}): super._();
  

@override final  String generationId;
 final  String assistantMessageId;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GenerationEvent_StartedCopyWith<GenerationEvent_Started> get copyWith => _$GenerationEvent_StartedCopyWithImpl<GenerationEvent_Started>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is GenerationEvent_Started&&(identical(other.generationId, generationId) || other.generationId == generationId)&&(identical(other.assistantMessageId, assistantMessageId) || other.assistantMessageId == assistantMessageId));
}


@override
int get hashCode {
    return Object.hash(runtimeType,generationId,assistantMessageId);
}

@override
String toString() {
    return 'GenerationEvent.started(generationId: $generationId, assistantMessageId: $assistantMessageId)';
}


}

/// @nodoc
abstract mixin class $GenerationEvent_StartedCopyWith<$Res> implements $GenerationEventCopyWith<$Res> {
  factory $GenerationEvent_StartedCopyWith(GenerationEvent_Started value, $Res Function(GenerationEvent_Started) _then) = _$GenerationEvent_StartedCopyWithImpl;
@override @useResult
$Res call({
 String generationId, String assistantMessageId
});




}
/// @nodoc
class _$GenerationEvent_StartedCopyWithImpl<$Res>
    implements $GenerationEvent_StartedCopyWith<$Res> {
  _$GenerationEvent_StartedCopyWithImpl(this._self, this._then);

  final GenerationEvent_Started _self;
  final $Res Function(GenerationEvent_Started) _then;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? generationId = null,Object? assistantMessageId = null,}) {
  return _then(GenerationEvent_Started(
generationId: null == generationId ? _self.generationId : generationId // ignore: cast_nullable_to_non_nullable
as String,assistantMessageId: null == assistantMessageId ? _self.assistantMessageId : assistantMessageId // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class GenerationEvent_TextDelta extends GenerationEvent {
  const GenerationEvent_TextDelta({required this.generationId, required this.assistantMessageId, required this.delta}): super._();
  

@override final  String generationId;
 final  String assistantMessageId;
 final  String delta;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GenerationEvent_TextDeltaCopyWith<GenerationEvent_TextDelta> get copyWith => _$GenerationEvent_TextDeltaCopyWithImpl<GenerationEvent_TextDelta>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is GenerationEvent_TextDelta&&(identical(other.generationId, generationId) || other.generationId == generationId)&&(identical(other.assistantMessageId, assistantMessageId) || other.assistantMessageId == assistantMessageId)&&(identical(other.delta, delta) || other.delta == delta));
}


@override
int get hashCode {
    return Object.hash(runtimeType,generationId,assistantMessageId,delta);
}

@override
String toString() {
    return 'GenerationEvent.textDelta(generationId: $generationId, assistantMessageId: $assistantMessageId, delta: $delta)';
}


}

/// @nodoc
abstract mixin class $GenerationEvent_TextDeltaCopyWith<$Res> implements $GenerationEventCopyWith<$Res> {
  factory $GenerationEvent_TextDeltaCopyWith(GenerationEvent_TextDelta value, $Res Function(GenerationEvent_TextDelta) _then) = _$GenerationEvent_TextDeltaCopyWithImpl;
@override @useResult
$Res call({
 String generationId, String assistantMessageId, String delta
});




}
/// @nodoc
class _$GenerationEvent_TextDeltaCopyWithImpl<$Res>
    implements $GenerationEvent_TextDeltaCopyWith<$Res> {
  _$GenerationEvent_TextDeltaCopyWithImpl(this._self, this._then);

  final GenerationEvent_TextDelta _self;
  final $Res Function(GenerationEvent_TextDelta) _then;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? generationId = null,Object? assistantMessageId = null,Object? delta = null,}) {
  return _then(GenerationEvent_TextDelta(
generationId: null == generationId ? _self.generationId : generationId // ignore: cast_nullable_to_non_nullable
as String,assistantMessageId: null == assistantMessageId ? _self.assistantMessageId : assistantMessageId // ignore: cast_nullable_to_non_nullable
as String,delta: null == delta ? _self.delta : delta // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class GenerationEvent_ReasoningDelta extends GenerationEvent {
  const GenerationEvent_ReasoningDelta({required this.generationId, required this.assistantMessageId, required this.delta}): super._();
  

@override final  String generationId;
 final  String assistantMessageId;
 final  String delta;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GenerationEvent_ReasoningDeltaCopyWith<GenerationEvent_ReasoningDelta> get copyWith => _$GenerationEvent_ReasoningDeltaCopyWithImpl<GenerationEvent_ReasoningDelta>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is GenerationEvent_ReasoningDelta&&(identical(other.generationId, generationId) || other.generationId == generationId)&&(identical(other.assistantMessageId, assistantMessageId) || other.assistantMessageId == assistantMessageId)&&(identical(other.delta, delta) || other.delta == delta));
}


@override
int get hashCode {
    return Object.hash(runtimeType,generationId,assistantMessageId,delta);
}

@override
String toString() {
    return 'GenerationEvent.reasoningDelta(generationId: $generationId, assistantMessageId: $assistantMessageId, delta: $delta)';
}


}

/// @nodoc
abstract mixin class $GenerationEvent_ReasoningDeltaCopyWith<$Res> implements $GenerationEventCopyWith<$Res> {
  factory $GenerationEvent_ReasoningDeltaCopyWith(GenerationEvent_ReasoningDelta value, $Res Function(GenerationEvent_ReasoningDelta) _then) = _$GenerationEvent_ReasoningDeltaCopyWithImpl;
@override @useResult
$Res call({
 String generationId, String assistantMessageId, String delta
});




}
/// @nodoc
class _$GenerationEvent_ReasoningDeltaCopyWithImpl<$Res>
    implements $GenerationEvent_ReasoningDeltaCopyWith<$Res> {
  _$GenerationEvent_ReasoningDeltaCopyWithImpl(this._self, this._then);

  final GenerationEvent_ReasoningDelta _self;
  final $Res Function(GenerationEvent_ReasoningDelta) _then;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? generationId = null,Object? assistantMessageId = null,Object? delta = null,}) {
  return _then(GenerationEvent_ReasoningDelta(
generationId: null == generationId ? _self.generationId : generationId // ignore: cast_nullable_to_non_nullable
as String,assistantMessageId: null == assistantMessageId ? _self.assistantMessageId : assistantMessageId // ignore: cast_nullable_to_non_nullable
as String,delta: null == delta ? _self.delta : delta // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class GenerationEvent_UsageUpdated extends GenerationEvent {
  const GenerationEvent_UsageUpdated({required this.generationId, this.inputTokens, this.outputTokens, this.totalTokens}): super._();
  

@override final  String generationId;
 final  BigInt? inputTokens;
 final  BigInt? outputTokens;
 final  BigInt? totalTokens;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GenerationEvent_UsageUpdatedCopyWith<GenerationEvent_UsageUpdated> get copyWith => _$GenerationEvent_UsageUpdatedCopyWithImpl<GenerationEvent_UsageUpdated>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is GenerationEvent_UsageUpdated&&(identical(other.generationId, generationId) || other.generationId == generationId)&&(identical(other.inputTokens, inputTokens) || other.inputTokens == inputTokens)&&(identical(other.outputTokens, outputTokens) || other.outputTokens == outputTokens)&&(identical(other.totalTokens, totalTokens) || other.totalTokens == totalTokens));
}


@override
int get hashCode {
    return Object.hash(runtimeType,generationId,inputTokens,outputTokens,totalTokens);
}

@override
String toString() {
    return 'GenerationEvent.usageUpdated(generationId: $generationId, inputTokens: $inputTokens, outputTokens: $outputTokens, totalTokens: $totalTokens)';
}


}

/// @nodoc
abstract mixin class $GenerationEvent_UsageUpdatedCopyWith<$Res> implements $GenerationEventCopyWith<$Res> {
  factory $GenerationEvent_UsageUpdatedCopyWith(GenerationEvent_UsageUpdated value, $Res Function(GenerationEvent_UsageUpdated) _then) = _$GenerationEvent_UsageUpdatedCopyWithImpl;
@override @useResult
$Res call({
 String generationId, BigInt? inputTokens, BigInt? outputTokens, BigInt? totalTokens
});




}
/// @nodoc
class _$GenerationEvent_UsageUpdatedCopyWithImpl<$Res>
    implements $GenerationEvent_UsageUpdatedCopyWith<$Res> {
  _$GenerationEvent_UsageUpdatedCopyWithImpl(this._self, this._then);

  final GenerationEvent_UsageUpdated _self;
  final $Res Function(GenerationEvent_UsageUpdated) _then;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? generationId = null,Object? inputTokens = freezed,Object? outputTokens = freezed,Object? totalTokens = freezed,}) {
  return _then(GenerationEvent_UsageUpdated(
generationId: null == generationId ? _self.generationId : generationId // ignore: cast_nullable_to_non_nullable
as String,inputTokens: freezed == inputTokens ? _self.inputTokens : inputTokens // ignore: cast_nullable_to_non_nullable
as BigInt?,outputTokens: freezed == outputTokens ? _self.outputTokens : outputTokens // ignore: cast_nullable_to_non_nullable
as BigInt?,totalTokens: freezed == totalTokens ? _self.totalTokens : totalTokens // ignore: cast_nullable_to_non_nullable
as BigInt?,
  ));
}


}

/// @nodoc


class GenerationEvent_ToolStateUpdated extends GenerationEvent {
  const GenerationEvent_ToolStateUpdated({required this.generationId, required this.toolRunId, required this.toolName, required this.status}): super._();
  

@override final  String generationId;
 final  String toolRunId;
 final  String toolName;
 final  ToolStateView status;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GenerationEvent_ToolStateUpdatedCopyWith<GenerationEvent_ToolStateUpdated> get copyWith => _$GenerationEvent_ToolStateUpdatedCopyWithImpl<GenerationEvent_ToolStateUpdated>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is GenerationEvent_ToolStateUpdated&&(identical(other.generationId, generationId) || other.generationId == generationId)&&(identical(other.toolRunId, toolRunId) || other.toolRunId == toolRunId)&&(identical(other.toolName, toolName) || other.toolName == toolName)&&(identical(other.status, status) || other.status == status));
}


@override
int get hashCode {
    return Object.hash(runtimeType,generationId,toolRunId,toolName,status);
}

@override
String toString() {
    return 'GenerationEvent.toolStateUpdated(generationId: $generationId, toolRunId: $toolRunId, toolName: $toolName, status: $status)';
}


}

/// @nodoc
abstract mixin class $GenerationEvent_ToolStateUpdatedCopyWith<$Res> implements $GenerationEventCopyWith<$Res> {
  factory $GenerationEvent_ToolStateUpdatedCopyWith(GenerationEvent_ToolStateUpdated value, $Res Function(GenerationEvent_ToolStateUpdated) _then) = _$GenerationEvent_ToolStateUpdatedCopyWithImpl;
@override @useResult
$Res call({
 String generationId, String toolRunId, String toolName, ToolStateView status
});




}
/// @nodoc
class _$GenerationEvent_ToolStateUpdatedCopyWithImpl<$Res>
    implements $GenerationEvent_ToolStateUpdatedCopyWith<$Res> {
  _$GenerationEvent_ToolStateUpdatedCopyWithImpl(this._self, this._then);

  final GenerationEvent_ToolStateUpdated _self;
  final $Res Function(GenerationEvent_ToolStateUpdated) _then;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? generationId = null,Object? toolRunId = null,Object? toolName = null,Object? status = null,}) {
  return _then(GenerationEvent_ToolStateUpdated(
generationId: null == generationId ? _self.generationId : generationId // ignore: cast_nullable_to_non_nullable
as String,toolRunId: null == toolRunId ? _self.toolRunId : toolRunId // ignore: cast_nullable_to_non_nullable
as String,toolName: null == toolName ? _self.toolName : toolName // ignore: cast_nullable_to_non_nullable
as String,status: null == status ? _self.status : status // ignore: cast_nullable_to_non_nullable
as ToolStateView,
  ));
}


}

/// @nodoc


class GenerationEvent_Completed extends GenerationEvent {
  const GenerationEvent_Completed({required this.generationId, required this.assistantMessageId}): super._();
  

@override final  String generationId;
 final  String assistantMessageId;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GenerationEvent_CompletedCopyWith<GenerationEvent_Completed> get copyWith => _$GenerationEvent_CompletedCopyWithImpl<GenerationEvent_Completed>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is GenerationEvent_Completed&&(identical(other.generationId, generationId) || other.generationId == generationId)&&(identical(other.assistantMessageId, assistantMessageId) || other.assistantMessageId == assistantMessageId));
}


@override
int get hashCode {
    return Object.hash(runtimeType,generationId,assistantMessageId);
}

@override
String toString() {
    return 'GenerationEvent.completed(generationId: $generationId, assistantMessageId: $assistantMessageId)';
}


}

/// @nodoc
abstract mixin class $GenerationEvent_CompletedCopyWith<$Res> implements $GenerationEventCopyWith<$Res> {
  factory $GenerationEvent_CompletedCopyWith(GenerationEvent_Completed value, $Res Function(GenerationEvent_Completed) _then) = _$GenerationEvent_CompletedCopyWithImpl;
@override @useResult
$Res call({
 String generationId, String assistantMessageId
});




}
/// @nodoc
class _$GenerationEvent_CompletedCopyWithImpl<$Res>
    implements $GenerationEvent_CompletedCopyWith<$Res> {
  _$GenerationEvent_CompletedCopyWithImpl(this._self, this._then);

  final GenerationEvent_Completed _self;
  final $Res Function(GenerationEvent_Completed) _then;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? generationId = null,Object? assistantMessageId = null,}) {
  return _then(GenerationEvent_Completed(
generationId: null == generationId ? _self.generationId : generationId // ignore: cast_nullable_to_non_nullable
as String,assistantMessageId: null == assistantMessageId ? _self.assistantMessageId : assistantMessageId // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class GenerationEvent_Cancelled extends GenerationEvent {
  const GenerationEvent_Cancelled({required this.generationId, required this.assistantMessageId}): super._();
  

@override final  String generationId;
 final  String assistantMessageId;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GenerationEvent_CancelledCopyWith<GenerationEvent_Cancelled> get copyWith => _$GenerationEvent_CancelledCopyWithImpl<GenerationEvent_Cancelled>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is GenerationEvent_Cancelled&&(identical(other.generationId, generationId) || other.generationId == generationId)&&(identical(other.assistantMessageId, assistantMessageId) || other.assistantMessageId == assistantMessageId));
}


@override
int get hashCode {
    return Object.hash(runtimeType,generationId,assistantMessageId);
}

@override
String toString() {
    return 'GenerationEvent.cancelled(generationId: $generationId, assistantMessageId: $assistantMessageId)';
}


}

/// @nodoc
abstract mixin class $GenerationEvent_CancelledCopyWith<$Res> implements $GenerationEventCopyWith<$Res> {
  factory $GenerationEvent_CancelledCopyWith(GenerationEvent_Cancelled value, $Res Function(GenerationEvent_Cancelled) _then) = _$GenerationEvent_CancelledCopyWithImpl;
@override @useResult
$Res call({
 String generationId, String assistantMessageId
});




}
/// @nodoc
class _$GenerationEvent_CancelledCopyWithImpl<$Res>
    implements $GenerationEvent_CancelledCopyWith<$Res> {
  _$GenerationEvent_CancelledCopyWithImpl(this._self, this._then);

  final GenerationEvent_Cancelled _self;
  final $Res Function(GenerationEvent_Cancelled) _then;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? generationId = null,Object? assistantMessageId = null,}) {
  return _then(GenerationEvent_Cancelled(
generationId: null == generationId ? _self.generationId : generationId // ignore: cast_nullable_to_non_nullable
as String,assistantMessageId: null == assistantMessageId ? _self.assistantMessageId : assistantMessageId // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class GenerationEvent_Failed extends GenerationEvent {
  const GenerationEvent_Failed({required this.generationId, required this.assistantMessageId, required this.error, required this.terminalPersisted}): super._();
  

@override final  String generationId;
 final  String assistantMessageId;
 final  CoreError error;
/// Whether this generation reached a durably committed terminal state.
 final  bool terminalPersisted;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GenerationEvent_FailedCopyWith<GenerationEvent_Failed> get copyWith => _$GenerationEvent_FailedCopyWithImpl<GenerationEvent_Failed>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is GenerationEvent_Failed&&(identical(other.generationId, generationId) || other.generationId == generationId)&&(identical(other.assistantMessageId, assistantMessageId) || other.assistantMessageId == assistantMessageId)&&(identical(other.error, error) || other.error == error)&&(identical(other.terminalPersisted, terminalPersisted) || other.terminalPersisted == terminalPersisted));
}


@override
int get hashCode {
    return Object.hash(runtimeType,generationId,assistantMessageId,error,terminalPersisted);
}

@override
String toString() {
    return 'GenerationEvent.failed(generationId: $generationId, assistantMessageId: $assistantMessageId, error: $error, terminalPersisted: $terminalPersisted)';
}


}

/// @nodoc
abstract mixin class $GenerationEvent_FailedCopyWith<$Res> implements $GenerationEventCopyWith<$Res> {
  factory $GenerationEvent_FailedCopyWith(GenerationEvent_Failed value, $Res Function(GenerationEvent_Failed) _then) = _$GenerationEvent_FailedCopyWithImpl;
@override @useResult
$Res call({
 String generationId, String assistantMessageId, CoreError error, bool terminalPersisted
});




}
/// @nodoc
class _$GenerationEvent_FailedCopyWithImpl<$Res>
    implements $GenerationEvent_FailedCopyWith<$Res> {
  _$GenerationEvent_FailedCopyWithImpl(this._self, this._then);

  final GenerationEvent_Failed _self;
  final $Res Function(GenerationEvent_Failed) _then;

/// Create a copy of GenerationEvent
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? generationId = null,Object? assistantMessageId = null,Object? error = null,Object? terminalPersisted = null,}) {
  return _then(GenerationEvent_Failed(
generationId: null == generationId ? _self.generationId : generationId // ignore: cast_nullable_to_non_nullable
as String,assistantMessageId: null == assistantMessageId ? _self.assistantMessageId : assistantMessageId // ignore: cast_nullable_to_non_nullable
as String,error: null == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as CoreError,terminalPersisted: null == terminalPersisted ? _self.terminalPersisted : terminalPersisted // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$GenerationWatchUpdate {

 BigInt get revision;
/// Create a copy of GenerationWatchUpdate
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GenerationWatchUpdateCopyWith<GenerationWatchUpdate> get copyWith => _$GenerationWatchUpdateCopyWithImpl<GenerationWatchUpdate>(this as GenerationWatchUpdate, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as GenerationWatchUpdate;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is GenerationWatchUpdate&&(identical(other.revision, _this.revision) || other.revision == _this.revision));
}


@override
int get hashCode {
  final _this = this as GenerationWatchUpdate;
  return Object.hash(runtimeType,_this.revision);
}

@override
String toString() {
  final _this = this as GenerationWatchUpdate;
  return 'GenerationWatchUpdate(revision: ${_this.revision})';
}


}

/// @nodoc
abstract mixin class $GenerationWatchUpdateCopyWith<$Res>  {
  factory $GenerationWatchUpdateCopyWith(GenerationWatchUpdate value, $Res Function(GenerationWatchUpdate) _then) = _$GenerationWatchUpdateCopyWithImpl;
@useResult
$Res call({
 BigInt revision
});




}
/// @nodoc
class _$GenerationWatchUpdateCopyWithImpl<$Res>
    implements $GenerationWatchUpdateCopyWith<$Res> {
  _$GenerationWatchUpdateCopyWithImpl(this._self, this._then);

  final GenerationWatchUpdate _self;
  final $Res Function(GenerationWatchUpdate) _then;

/// Create a copy of GenerationWatchUpdate
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? revision = null,}) {
  return _then(_self.copyWith(
revision: null == revision ? _self.revision : revision // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}

}


/// Adds pattern-matching-related methods to [GenerationWatchUpdate].
extension GenerationWatchUpdatePatterns on GenerationWatchUpdate {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( GenerationWatchUpdate_Snapshot value)?  snapshot,TResult Function( GenerationWatchUpdate_Event value)?  event,required TResult orElse(),}){
final _that = this;
switch (_that) {
case GenerationWatchUpdate_Snapshot() when snapshot != null:
return snapshot(_that);case GenerationWatchUpdate_Event() when event != null:
return event(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( GenerationWatchUpdate_Snapshot value)  snapshot,required TResult Function( GenerationWatchUpdate_Event value)  event,}){
final _that = this;
switch (_that) {
case GenerationWatchUpdate_Snapshot():
return snapshot(_that);case GenerationWatchUpdate_Event():
return event(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( GenerationWatchUpdate_Snapshot value)?  snapshot,TResult? Function( GenerationWatchUpdate_Event value)?  event,}){
final _that = this;
switch (_that) {
case GenerationWatchUpdate_Snapshot() when snapshot != null:
return snapshot(_that);case GenerationWatchUpdate_Event() when event != null:
return event(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( BigInt revision,  List<GenerationSnapshot> generations)?  snapshot,TResult Function( BigInt revision,  String conversationId,  GenerationEvent event)?  event,required TResult orElse(),}) {final _that = this;
switch (_that) {
case GenerationWatchUpdate_Snapshot() when snapshot != null:
return snapshot(_that.revision,_that.generations);case GenerationWatchUpdate_Event() when event != null:
return event(_that.revision,_that.conversationId,_that.event);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( BigInt revision,  List<GenerationSnapshot> generations)  snapshot,required TResult Function( BigInt revision,  String conversationId,  GenerationEvent event)  event,}) {final _that = this;
switch (_that) {
case GenerationWatchUpdate_Snapshot():
return snapshot(_that.revision,_that.generations);case GenerationWatchUpdate_Event():
return event(_that.revision,_that.conversationId,_that.event);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( BigInt revision,  List<GenerationSnapshot> generations)?  snapshot,TResult? Function( BigInt revision,  String conversationId,  GenerationEvent event)?  event,}) {final _that = this;
switch (_that) {
case GenerationWatchUpdate_Snapshot() when snapshot != null:
return snapshot(_that.revision,_that.generations);case GenerationWatchUpdate_Event() when event != null:
return event(_that.revision,_that.conversationId,_that.event);case _:
  return null;

}
}

}

/// @nodoc


class GenerationWatchUpdate_Snapshot extends GenerationWatchUpdate {
  const GenerationWatchUpdate_Snapshot({required this.revision, required  List<GenerationSnapshot> generations}): _generations = generations,super._();
  

@override final  BigInt revision;
 final  List<GenerationSnapshot> _generations;
 List<GenerationSnapshot> get generations {
  if (_generations is EqualUnmodifiableListView) return _generations;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_generations);
}


/// Create a copy of GenerationWatchUpdate
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GenerationWatchUpdate_SnapshotCopyWith<GenerationWatchUpdate_Snapshot> get copyWith => _$GenerationWatchUpdate_SnapshotCopyWithImpl<GenerationWatchUpdate_Snapshot>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is GenerationWatchUpdate_Snapshot&&(identical(other.revision, revision) || other.revision == revision)&&const DeepCollectionEquality().equals(other.generations, _generations));
}


@override
int get hashCode {
    return Object.hash(runtimeType,revision,const DeepCollectionEquality().hash(_generations));
}

@override
String toString() {
    return 'GenerationWatchUpdate.snapshot(revision: $revision, generations: $generations)';
}


}

/// @nodoc
abstract mixin class $GenerationWatchUpdate_SnapshotCopyWith<$Res> implements $GenerationWatchUpdateCopyWith<$Res> {
  factory $GenerationWatchUpdate_SnapshotCopyWith(GenerationWatchUpdate_Snapshot value, $Res Function(GenerationWatchUpdate_Snapshot) _then) = _$GenerationWatchUpdate_SnapshotCopyWithImpl;
@override @useResult
$Res call({
 BigInt revision, List<GenerationSnapshot> generations
});




}
/// @nodoc
class _$GenerationWatchUpdate_SnapshotCopyWithImpl<$Res>
    implements $GenerationWatchUpdate_SnapshotCopyWith<$Res> {
  _$GenerationWatchUpdate_SnapshotCopyWithImpl(this._self, this._then);

  final GenerationWatchUpdate_Snapshot _self;
  final $Res Function(GenerationWatchUpdate_Snapshot) _then;

/// Create a copy of GenerationWatchUpdate
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? revision = null,Object? generations = null,}) {
  return _then(GenerationWatchUpdate_Snapshot(
revision: null == revision ? _self.revision : revision // ignore: cast_nullable_to_non_nullable
as BigInt,generations: null == generations ? _self._generations : generations // ignore: cast_nullable_to_non_nullable
as List<GenerationSnapshot>,
  ));
}


}

/// @nodoc


class GenerationWatchUpdate_Event extends GenerationWatchUpdate {
  const GenerationWatchUpdate_Event({required this.revision, required this.conversationId, required this.event}): super._();
  

@override final  BigInt revision;
 final  String conversationId;
 final  GenerationEvent event;

/// Create a copy of GenerationWatchUpdate
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GenerationWatchUpdate_EventCopyWith<GenerationWatchUpdate_Event> get copyWith => _$GenerationWatchUpdate_EventCopyWithImpl<GenerationWatchUpdate_Event>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is GenerationWatchUpdate_Event&&(identical(other.revision, revision) || other.revision == revision)&&(identical(other.conversationId, conversationId) || other.conversationId == conversationId)&&(identical(other.event, event) || other.event == event));
}


@override
int get hashCode {
    return Object.hash(runtimeType,revision,conversationId,event);
}

@override
String toString() {
    return 'GenerationWatchUpdate.event(revision: $revision, conversationId: $conversationId, event: $event)';
}


}

/// @nodoc
abstract mixin class $GenerationWatchUpdate_EventCopyWith<$Res> implements $GenerationWatchUpdateCopyWith<$Res> {
  factory $GenerationWatchUpdate_EventCopyWith(GenerationWatchUpdate_Event value, $Res Function(GenerationWatchUpdate_Event) _then) = _$GenerationWatchUpdate_EventCopyWithImpl;
@override @useResult
$Res call({
 BigInt revision, String conversationId, GenerationEvent event
});


$GenerationEventCopyWith<$Res> get event;

}
/// @nodoc
class _$GenerationWatchUpdate_EventCopyWithImpl<$Res>
    implements $GenerationWatchUpdate_EventCopyWith<$Res> {
  _$GenerationWatchUpdate_EventCopyWithImpl(this._self, this._then);

  final GenerationWatchUpdate_Event _self;
  final $Res Function(GenerationWatchUpdate_Event) _then;

/// Create a copy of GenerationWatchUpdate
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? revision = null,Object? conversationId = null,Object? event = null,}) {
  return _then(GenerationWatchUpdate_Event(
revision: null == revision ? _self.revision : revision // ignore: cast_nullable_to_non_nullable
as BigInt,conversationId: null == conversationId ? _self.conversationId : conversationId // ignore: cast_nullable_to_non_nullable
as String,event: null == event ? _self.event : event // ignore: cast_nullable_to_non_nullable
as GenerationEvent,
  ));
}

/// Create a copy of GenerationWatchUpdate
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$GenerationEventCopyWith<$Res> get event {
  
  return $GenerationEventCopyWith<$Res>(_self.event, (value) {
    return _then(_self.copyWith(event: value));
  });
}
}

// dart format on
