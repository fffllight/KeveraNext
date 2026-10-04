// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint, type=warning, deprecated_member_use, deprecated_member_use_from_same_package
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'tavern.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// GENERATED CODE - DO NOT MODIFY BY HAND
// dart format off
T _$identity<T>(T value) => value;
/// @nodoc
mixin _$TavernVariableScope {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is TavernVariableScope);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'TavernVariableScope()';
}


}

/// @nodoc
class $TavernVariableScopeCopyWith<$Res>  {
$TavernVariableScopeCopyWith(TavernVariableScope _, $Res Function(TavernVariableScope) __);
}


/// Adds pattern-matching-related methods to [TavernVariableScope].
extension TavernVariableScopePatterns on TavernVariableScope {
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

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( TavernVariableScope_Global value)?  global,TResult Function( TavernVariableScope_Preset value)?  preset,TResult Function( TavernVariableScope_Character value)?  character,TResult Function( TavernVariableScope_Chat value)?  chat,TResult Function( TavernVariableScope_Message value)?  message,required TResult orElse(),}){
final _that = this;
switch (_that) {
case TavernVariableScope_Global() when global != null:
return global(_that);case TavernVariableScope_Preset() when preset != null:
return preset(_that);case TavernVariableScope_Character() when character != null:
return character(_that);case TavernVariableScope_Chat() when chat != null:
return chat(_that);case TavernVariableScope_Message() when message != null:
return message(_that);case _:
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

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( TavernVariableScope_Global value)  global,required TResult Function( TavernVariableScope_Preset value)  preset,required TResult Function( TavernVariableScope_Character value)  character,required TResult Function( TavernVariableScope_Chat value)  chat,required TResult Function( TavernVariableScope_Message value)  message,}){
final _that = this;
switch (_that) {
case TavernVariableScope_Global():
return global(_that);case TavernVariableScope_Preset():
return preset(_that);case TavernVariableScope_Character():
return character(_that);case TavernVariableScope_Chat():
return chat(_that);case TavernVariableScope_Message():
return message(_that);}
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

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( TavernVariableScope_Global value)?  global,TResult? Function( TavernVariableScope_Preset value)?  preset,TResult? Function( TavernVariableScope_Character value)?  character,TResult? Function( TavernVariableScope_Chat value)?  chat,TResult? Function( TavernVariableScope_Message value)?  message,}){
final _that = this;
switch (_that) {
case TavernVariableScope_Global() when global != null:
return global(_that);case TavernVariableScope_Preset() when preset != null:
return preset(_that);case TavernVariableScope_Character() when character != null:
return character(_that);case TavernVariableScope_Chat() when chat != null:
return chat(_that);case TavernVariableScope_Message() when message != null:
return message(_that);case _:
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

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function()?  global,TResult Function()?  preset,TResult Function()?  character,TResult Function()?  chat,TResult Function( String messageId)?  message,required TResult orElse(),}) {final _that = this;
switch (_that) {
case TavernVariableScope_Global() when global != null:
return global();case TavernVariableScope_Preset() when preset != null:
return preset();case TavernVariableScope_Character() when character != null:
return character();case TavernVariableScope_Chat() when chat != null:
return chat();case TavernVariableScope_Message() when message != null:
return message(_that.messageId);case _:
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

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function()  global,required TResult Function()  preset,required TResult Function()  character,required TResult Function()  chat,required TResult Function( String messageId)  message,}) {final _that = this;
switch (_that) {
case TavernVariableScope_Global():
return global();case TavernVariableScope_Preset():
return preset();case TavernVariableScope_Character():
return character();case TavernVariableScope_Chat():
return chat();case TavernVariableScope_Message():
return message(_that.messageId);}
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

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function()?  global,TResult? Function()?  preset,TResult? Function()?  character,TResult? Function()?  chat,TResult? Function( String messageId)?  message,}) {final _that = this;
switch (_that) {
case TavernVariableScope_Global() when global != null:
return global();case TavernVariableScope_Preset() when preset != null:
return preset();case TavernVariableScope_Character() when character != null:
return character();case TavernVariableScope_Chat() when chat != null:
return chat();case TavernVariableScope_Message() when message != null:
return message(_that.messageId);case _:
  return null;

}
}

}

/// @nodoc


class TavernVariableScope_Global extends TavernVariableScope {
  const TavernVariableScope_Global(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is TavernVariableScope_Global);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'TavernVariableScope.global()';
}


}




/// @nodoc


class TavernVariableScope_Preset extends TavernVariableScope {
  const TavernVariableScope_Preset(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is TavernVariableScope_Preset);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'TavernVariableScope.preset()';
}


}




/// @nodoc


class TavernVariableScope_Character extends TavernVariableScope {
  const TavernVariableScope_Character(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is TavernVariableScope_Character);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'TavernVariableScope.character()';
}


}




/// @nodoc


class TavernVariableScope_Chat extends TavernVariableScope {
  const TavernVariableScope_Chat(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is TavernVariableScope_Chat);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'TavernVariableScope.chat()';
}


}




/// @nodoc


class TavernVariableScope_Message extends TavernVariableScope {
  const TavernVariableScope_Message({required this.messageId}): super._();
  

 final  String messageId;

/// Create a copy of TavernVariableScope
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$TavernVariableScope_MessageCopyWith<TavernVariableScope_Message> get copyWith => _$TavernVariableScope_MessageCopyWithImpl<TavernVariableScope_Message>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is TavernVariableScope_Message&&(identical(other.messageId, messageId) || other.messageId == messageId));
}


@override
int get hashCode {
    return Object.hash(runtimeType,messageId);
}

@override
String toString() {
    return 'TavernVariableScope.message(messageId: $messageId)';
}


}

/// @nodoc
abstract mixin class $TavernVariableScope_MessageCopyWith<$Res> implements $TavernVariableScopeCopyWith<$Res> {
  factory $TavernVariableScope_MessageCopyWith(TavernVariableScope_Message value, $Res Function(TavernVariableScope_Message) _then) = _$TavernVariableScope_MessageCopyWithImpl;
@useResult
$Res call({
 String messageId
});




}
/// @nodoc
class _$TavernVariableScope_MessageCopyWithImpl<$Res>
    implements $TavernVariableScope_MessageCopyWith<$Res> {
  _$TavernVariableScope_MessageCopyWithImpl(this._self, this._then);

  final TavernVariableScope_Message _self;
  final $Res Function(TavernVariableScope_Message) _then;

/// Create a copy of TavernVariableScope
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? messageId = null,}) {
  return _then(TavernVariableScope_Message(
messageId: null == messageId ? _self.messageId : messageId // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

// dart format on
