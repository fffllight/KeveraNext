// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint, type=warning, deprecated_member_use, deprecated_member_use_from_same_package
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'domain.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// GENERATED CODE - DO NOT MODIFY BY HAND
// dart format off
T _$identity<T>(T value) => value;
/// @nodoc
mixin _$MomentAuthorView {

 String get name;
/// Create a copy of MomentAuthorView
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MomentAuthorViewCopyWith<MomentAuthorView> get copyWith => _$MomentAuthorViewCopyWithImpl<MomentAuthorView>(this as MomentAuthorView, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as MomentAuthorView;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is MomentAuthorView&&(identical(other.name, _this.name) || other.name == _this.name));
}


@override
int get hashCode {
  final _this = this as MomentAuthorView;
  return Object.hash(runtimeType,_this.name);
}

@override
String toString() {
  final _this = this as MomentAuthorView;
  return 'MomentAuthorView(name: ${_this.name})';
}


}

/// @nodoc
abstract mixin class $MomentAuthorViewCopyWith<$Res>  {
  factory $MomentAuthorViewCopyWith(MomentAuthorView value, $Res Function(MomentAuthorView) _then) = _$MomentAuthorViewCopyWithImpl;
@useResult
$Res call({
 String name
});




}
/// @nodoc
class _$MomentAuthorViewCopyWithImpl<$Res>
    implements $MomentAuthorViewCopyWith<$Res> {
  _$MomentAuthorViewCopyWithImpl(this._self, this._then);

  final MomentAuthorView _self;
  final $Res Function(MomentAuthorView) _then;

/// Create a copy of MomentAuthorView
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? name = null,}) {
  return _then(_self.copyWith(
name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,
  ));
}

}


/// Adds pattern-matching-related methods to [MomentAuthorView].
extension MomentAuthorViewPatterns on MomentAuthorView {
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

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( MomentAuthorView_Character value)?  character,TResult Function( MomentAuthorView_User value)?  user,required TResult orElse(),}){
final _that = this;
switch (_that) {
case MomentAuthorView_Character() when character != null:
return character(_that);case MomentAuthorView_User() when user != null:
return user(_that);case _:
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

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( MomentAuthorView_Character value)  character,required TResult Function( MomentAuthorView_User value)  user,}){
final _that = this;
switch (_that) {
case MomentAuthorView_Character():
return character(_that);case MomentAuthorView_User():
return user(_that);}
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

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( MomentAuthorView_Character value)?  character,TResult? Function( MomentAuthorView_User value)?  user,}){
final _that = this;
switch (_that) {
case MomentAuthorView_Character() when character != null:
return character(_that);case MomentAuthorView_User() when user != null:
return user(_that);case _:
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

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( String id,  String name,  String? imageAssetId)?  character,TResult Function( String name)?  user,required TResult orElse(),}) {final _that = this;
switch (_that) {
case MomentAuthorView_Character() when character != null:
return character(_that.id,_that.name,_that.imageAssetId);case MomentAuthorView_User() when user != null:
return user(_that.name);case _:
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

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( String id,  String name,  String? imageAssetId)  character,required TResult Function( String name)  user,}) {final _that = this;
switch (_that) {
case MomentAuthorView_Character():
return character(_that.id,_that.name,_that.imageAssetId);case MomentAuthorView_User():
return user(_that.name);}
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

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( String id,  String name,  String? imageAssetId)?  character,TResult? Function( String name)?  user,}) {final _that = this;
switch (_that) {
case MomentAuthorView_Character() when character != null:
return character(_that.id,_that.name,_that.imageAssetId);case MomentAuthorView_User() when user != null:
return user(_that.name);case _:
  return null;

}
}

}

/// @nodoc


class MomentAuthorView_Character extends MomentAuthorView {
  const MomentAuthorView_Character({required this.id, required this.name, this.imageAssetId}): super._();
  

 final  String id;
@override final  String name;
 final  String? imageAssetId;

/// Create a copy of MomentAuthorView
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MomentAuthorView_CharacterCopyWith<MomentAuthorView_Character> get copyWith => _$MomentAuthorView_CharacterCopyWithImpl<MomentAuthorView_Character>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is MomentAuthorView_Character&&(identical(other.id, id) || other.id == id)&&(identical(other.name, name) || other.name == name)&&(identical(other.imageAssetId, imageAssetId) || other.imageAssetId == imageAssetId));
}


@override
int get hashCode {
    return Object.hash(runtimeType,id,name,imageAssetId);
}

@override
String toString() {
    return 'MomentAuthorView.character(id: $id, name: $name, imageAssetId: $imageAssetId)';
}


}

/// @nodoc
abstract mixin class $MomentAuthorView_CharacterCopyWith<$Res> implements $MomentAuthorViewCopyWith<$Res> {
  factory $MomentAuthorView_CharacterCopyWith(MomentAuthorView_Character value, $Res Function(MomentAuthorView_Character) _then) = _$MomentAuthorView_CharacterCopyWithImpl;
@override @useResult
$Res call({
 String id, String name, String? imageAssetId
});




}
/// @nodoc
class _$MomentAuthorView_CharacterCopyWithImpl<$Res>
    implements $MomentAuthorView_CharacterCopyWith<$Res> {
  _$MomentAuthorView_CharacterCopyWithImpl(this._self, this._then);

  final MomentAuthorView_Character _self;
  final $Res Function(MomentAuthorView_Character) _then;

/// Create a copy of MomentAuthorView
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? id = null,Object? name = null,Object? imageAssetId = freezed,}) {
  return _then(MomentAuthorView_Character(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,imageAssetId: freezed == imageAssetId ? _self.imageAssetId : imageAssetId // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc


class MomentAuthorView_User extends MomentAuthorView {
  const MomentAuthorView_User({required this.name}): super._();
  

@override final  String name;

/// Create a copy of MomentAuthorView
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MomentAuthorView_UserCopyWith<MomentAuthorView_User> get copyWith => _$MomentAuthorView_UserCopyWithImpl<MomentAuthorView_User>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is MomentAuthorView_User&&(identical(other.name, name) || other.name == name));
}


@override
int get hashCode {
    return Object.hash(runtimeType,name);
}

@override
String toString() {
    return 'MomentAuthorView.user(name: $name)';
}


}

/// @nodoc
abstract mixin class $MomentAuthorView_UserCopyWith<$Res> implements $MomentAuthorViewCopyWith<$Res> {
  factory $MomentAuthorView_UserCopyWith(MomentAuthorView_User value, $Res Function(MomentAuthorView_User) _then) = _$MomentAuthorView_UserCopyWithImpl;
@override @useResult
$Res call({
 String name
});




}
/// @nodoc
class _$MomentAuthorView_UserCopyWithImpl<$Res>
    implements $MomentAuthorView_UserCopyWith<$Res> {
  _$MomentAuthorView_UserCopyWithImpl(this._self, this._then);

  final MomentAuthorView_User _self;
  final $Res Function(MomentAuthorView_User) _then;

/// Create a copy of MomentAuthorView
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? name = null,}) {
  return _then(MomentAuthorView_User(
name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

// dart format on
