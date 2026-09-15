# These logger initializers call Class.getPackage().getName(). Moving their
# classes to the default package makes getPackage() null on Android.
-keepnames class org.yaml.snakeyaml.TypeDescription
-keepnames class org.yaml.snakeyaml.introspector.PropertySubstitute

# DebugConfig's YAML fields/constructor are retained by GeckoView's consumer
# ReflectionTarget rules. Do not replace those rules or disable shrinking.
